"""Conservative Linux cache rotation. Never descend into a release or a developer's toolchain."""

import os
import re
import stat
import sys
from contextlib import ExitStack

from .build import DEV


def plan():
    base = DEV / "debug"
    if not base.is_dir() or base.resolve() != base:
        return []
    tag = DEV / "CACHEDIR.TAG"
    if (
        tag.is_symlink()
        or not tag.is_file()
        or not tag.read_bytes().startswith(b"Signature: 8a477f597d28d172789f06886806bc55")
    ):
        return []
    paths = []
    # Cargo 1.100 keeps superseded images in distinct hashed output directories.
    # Leave Cargo's internal files in place, and let it fingerprint/relink on demand.
    exe = base / "violet"
    if exe.is_file():
        for path in base.glob("build/violet-app/*/out/violet"):
            if not re.fullmatch("[0-9a-f]{16}", path.parents[1].name):
                continue
            s = path.lstat()
            if (
                path.resolve() == path
                and stat.S_ISREG(s.st_mode)
                and s.st_nlink == 1
                and s.st_uid == os.geteuid()
                and s.st_mtime_ns < exe.stat().st_mtime_ns
                and path.with_suffix(".d").is_file()
                and (path.parents[1] / "fingerprint").is_dir()
            ):
                with path.open("rb") as f:
                    if f.read(4) == b"\x7fELF":
                        paths.append(path)
    # Only list known per-crate files. Never recursively delete a directory.
    variants = {}
    for d in (base / "incremental").glob("violet*-*"):
        if (
            d.resolve() != d
            or not d.is_dir()
            or not re.fullmatch(r"violet(?:_[a-z_]+)?-[a-z0-9]{10,18}", d.name)
        ):
            continue
        files = [
            p
            for p in d.glob("s-*/*")
            if p.name in {"dep-graph.bin", "work-products.bin", "query-cache.bin"}
            or re.fullmatch(r"[0-9a-z]{16,36}\.o", p.name)
        ]
        if not files or any(
            not p.is_file()
            or p.resolve() != p
            or p.lstat().st_uid != os.geteuid()
            or p.stat().st_nlink != 1
            for p in files
        ):
            continue
        if not any(p.name == "dep-graph.bin" for p in files):
            continue
        variants.setdefault(d.name.split("-")[0], []).append(
            (max(p.stat().st_mtime_ns for p in files), d.name, files)
        )
    for sets in variants.values():
        for _, _, files in sorted(sets, reverse=True)[3:]:
            paths.extend(files)
    return paths


def trim(apply):
    if not sys.platform.startswith("linux"):
        return {"candidate_bytes": 0, "removed_bytes": 0, "reason": "Linux lock checks required"}
    import fcntl

    import storage

    base = DEV / "debug"
    with ExitStack() as stack:
        if apply:
            storage.check_root()
            if base.resolve() != base or not (base / ".cargo-lock").is_file():
                raise ValueError("Not a native dev cache")
            for label in storage.LOCKS:
                lock = base / label
                if not lock.exists():
                    continue
                if lock.is_symlink() or not lock.is_file():
                    raise ValueError("Invalid Cargo lock")
                stream = stack.enter_context(lock.open("r+b"))
                fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
                fcntl.lockf(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)

        def identity(p):
            s = p.lstat()
            return s.st_dev, s.st_ino, s.st_nlink, s.st_size, s.st_mtime_ns, s.st_blocks * 512

        items = {p: identity(p) for p in plan()}
        freed = 0
        if apply and items:
            storage.check_idle({p.parent for p in items})
            for path, row in items.items():
                if row[2] != 1 or identity(path) != row or path.resolve() != path:
                    raise ValueError("Dev cache changed during inspection")
            for path, row in items.items():
                path.unlink()
                freed += row[-1]
        return {
            "candidate_bytes": sum(v[-1] for v in items.values()),
            "files": len(items),
            "removed_bytes": freed,
        }
