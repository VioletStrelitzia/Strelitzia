"""Losslessly archive generated bench inputs before retiring their loose copies.

List only by default. Keep measurements, page plans and symbol orders in
place. The index names each tar member and hash relative to the checkout.
"""

import argparse
import functools
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import tarfile
import tempfile
import time
from pathlib import Path

from storage import ROOT, TARGET, check_idle, check_root

TEN = hashlib.sha256(b"0123456789abcde\n" * 655360).hexdigest()


def digest(stream):
    result = hashlib.sha256()
    while data := stream.read(1 << 20):
        result.update(data)
    return result.hexdigest()


def signature(path):
    s = path.lstat()
    if (
        not stat.S_ISREG(s.st_mode)
        or s.st_nlink != 1
        or s.st_uid != os.geteuid()
        or path.resolve() != path
    ):
        raise ValueError(f"Unexpected link, file type or owner: {path}")
    return s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns, s.st_ctime_ns, s.st_mode


def candidate(path, cutoff):
    """Ignore shared or unrecognized inputs during discovery only.

    A retained training profile may have a second name in a private build.
    Both names must remain intact. Changes after discovery are still errors.
    """
    try:
        first = signature(path)
        if first[3] <= cutoff * 1e9 and not os.listxattr(path, follow_symlinks=False):
            return first
    except (FileNotFoundError, ValueError):
        return None
    return None


def collect():
    cutoff = time.time() - 3600
    for directory in sorted(TARGET.glob("bench-*")):
        if (
            not re.fullmatch(r"bench-[a-zA-Z0-9]{6}", directory.name)
            or directory.is_symlink()
            or not directory.is_dir()
            or directory.stat().st_mtime > cutoff
        ):
            continue
        # A matching basename alone is insufficient evidence.
        marker = directory / "weston.log"
        if (
            marker.is_symlink()
            or not marker.is_file()
            or marker.stat().st_mtime > cutoff
        ):
            continue
        for path in sorted(directory.iterdir()):
            if not re.fullmatch(r"TenMiB\.txt|calls-(?:boot|[0-9]+)", path.name):
                continue
            first = candidate(path, cutoff)
            if first is None:
                continue
            with path.open("rb") as f:
                prefix = f.read(32)
                f.seek(0)
                sha = digest(f)
            if path.name == "TenMiB.txt" and sha != TEN:
                continue
            if path.name.startswith("calls-") and not prefix.startswith(
                b"# callgrind format\n"
            ):
                continue
            if first == signature(path):
                yield path, first, sha


@functools.lru_cache(maxsize=48)
def note_hash(number, count):
    prefix = f"# Note {number}\n\n"
    paragraph = "正文 **粗体** 和 [链接](example.md) 与 `code`。\n\n"
    return hashlib.sha256((prefix + paragraph * count).encode()).hexdigest()


def tab_notes():
    """Recognize only byte-exact generated notes in completed desktop runs."""
    cutoff = time.time() - 3600
    qa = TARGET / "qa"
    if qa.resolve() != qa:
        return
    for root in sorted(qa.glob("tabs-??????")):
        result = root / "results.json"
        notes = root / "notes"
        if (
            not re.fullmatch("tabs-[A-Za-z0-9]{6}", root.name)
            or root.is_symlink()
            or notes.is_symlink()
            or not notes.is_dir()
            or result.is_symlink()
            or not result.is_file()
            or result.stat().st_mtime > cutoff
        ):
            continue
        for i in range(12):
            f = notes / f"note-{i}.md"
            initial = candidate(f, cutoff)
            if initial is None or initial[2] > 3 << 20:
                continue
            with f.open("rb") as src:
                stamp = digest(src)
            if (
                any(
                    note_hash(i, count) == stamp
                    for count in (6000, 12000, 24000, 36000)
                )
                and signature(f) == initial
            ):
                yield f, initial, stamp


def verify(archive, files):
    remaining = {row["path"]: row for row in files}
    with subprocess.Popen(
        ["zstd", "-q", "-dc", archive], stdout=subprocess.PIPE
    ) as decoder:
        with tarfile.open(fileobj=decoder.stdout, mode="r|") as tar:
            for member in tar:
                row = remaining.pop(member.name)
                if (
                    not member.isfile()
                    or member.size != row["bytes"]
                    or stat.S_IMODE(member.mode) != row["mode"]
                    or digest(tar.extractfile(member)) != row["sha256"]
                ):
                    raise ValueError("Mismatch in " + member.name)
        # Drain the final tar padding and check zstd's exit status too.
        while decoder.stdout.read(1 << 20):
            pass
        if decoder.wait() != 0 or remaining:
            raise ValueError("Incomplete or corrupt archive")


def archive_files(records, apply):
    names = {str(p.relative_to(ROOT)): state for p, state, _ in records}
    files = [
        {
            "path": str(p.relative_to(ROOT)),
            "bytes": state[2],
            "mode": stat.S_IMODE(state[-1]),
            "sha256": sha,
        }
        for p, state, sha in records
    ]
    selected = sum(path.stat().st_blocks * 512 for path, _, _ in records)
    result = {
        "selected": len(files),
        "allocated_bytes": selected,
        "verified_10MiB": sum(r["sha256"] == TEN for r in files),
        "applied": False,
    }
    if not apply or not files:
        return result
    os.umask(0o077)
    base = TARGET / "archives"
    base.mkdir(exist_ok=True, mode=0o700)
    if base.resolve() != base:
        raise ValueError("Unexpected archive directory")
    root = Path(tempfile.mkdtemp(dir=base, prefix="verified-"))
    archive = root / "inputs.tar.zst"
    manifest = root / "index.json"
    check_idle([ROOT / name for name in names])
    before = shutil.disk_usage(TARGET).free
    env = os.environ.copy()
    env.pop("TAR_OPTIONS", None)
    subprocess.run(
        [
            "tar",
            "--no-recursion",
            "--null",
            "--verbatim-files-from",
            "--use-compress-program=zstd -q -T1 -6 --long=27",
            "-cf",
            archive,
            "-T",
            "-",
        ],
        input=b"".join(os.fsencode(n) + b"\0" for n in names),
        env=env,
        cwd=ROOT,
        check=True,
    )
    with archive.open("rb") as src:
        sha = digest(src)
        os.fsync(src.fileno())
    with manifest.open("x", encoding="utf-8") as dst:
        json.dump(
            {"archive": archive.name, "sha256": sha, "files": files}, dst, indent=2
        )
        dst.flush()
        os.fsync(dst.fileno())
    pair = (archive, manifest)
    sealed = tuple(map(signature, pair))
    recorded = json.loads(manifest.read_text(encoding="utf-8"))
    verify(archive, recorded["files"])
    if recorded["files"] != files or recorded["sha256"] != sha:
        raise ValueError("Incomplete index")
    for folder in [root, base, TARGET]:
        fd = os.open(folder, os.O_DIRECTORY)
        try:
            os.fsync(fd)
        finally:
            os.close(fd)
    check_idle([ROOT / name for name in names])
    if sealed != tuple(map(signature, pair)):
        raise ValueError("Archive changed during verification")
    retained = sum(x.stat().st_blocks * 512 for x in (archive, manifest, root))
    if retained >= selected:
        # These two files were created exclusively in this invocation.
        # A small diagnostic may cost more to archive than to keep loose.
        for path in pair:
            path.unlink()
        root.rmdir()
        result["reason"] = "No saving after including the index. Loose files retained."
        return result
    for name, state in names.items():
        if signature(ROOT / name) != state:
            raise ValueError("Changed while archiving: " + name)
    for name, state in names.items():
        p = ROOT / name
        if signature(p) != state:
            raise ValueError("Changed after verification: " + name)
        p.unlink()
    result.update(
        applied=True,
        archive=str(archive.relative_to(ROOT)),
        sha256=sha,
        retained_bytes=retained,
        before_free_bytes=before,
        after_free_bytes=shutil.disk_usage(TARGET).free,
    )
    return result


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument(
        "--apply",
        action="store_true",
        help="Archive, verify each file and remove exact loose copies",
    )
    args.add_argument(
        "--tab-notes",
        action="store_true",
        help="Select only verified synthetic notes from completed desktop tab tests",
    )
    opt = args.parse_args()
    check_root()
    inputs = tab_notes if opt.tab_notes else collect
    print(json.dumps(archive_files(list(inputs()), opt.apply), indent=2))
