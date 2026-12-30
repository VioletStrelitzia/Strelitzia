"""Inventory or trim Violet build and synthetic test caches on Linux.

Default mode never removes anything. The overview accounts for this checkout.
Only explicitly selected Cargo and test caches are eligible for removal.
"""

import argparse
import fcntl
import json
import math
import os
import re
import shutil
import stat
import subprocess
import time
from contextlib import ExitStack
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "target"
PROFILES = ("debug", "release")
CACHES = ("build", ".fingerprint", "deps", "incremental")
LOCKS = (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock")


def check_root():
    if (
        not (ROOT / "crates/violet-app/Cargo.toml").is_file()
        or not (ROOT / "Cargo.lock").is_file()
    ):
        raise ValueError("Run from a Violet source checkout")
    if not TARGET.is_dir() or TARGET.resolve() != TARGET:
        raise ValueError("Expected a real project target directory")
    if (ROOT / ".git").exists() and subprocess.check_output(
        ["git", "ls-files", "-z", "--", "target"], cwd=ROOT
    ):
        raise ValueError("Tracked paths under target")


def check_idle(paths):
    """Only examine references into these cache directories. No command lines or environments."""
    prefixes = tuple(str(p) + "/" for p in paths)
    names = {str(p) for p in paths}

    def check(p):
        if p.startswith(str(TARGET) + "/") and (p in names or p.startswith(prefixes)):
            raise RuntimeError("Cache is still in use: " + p)

    if not Path("/proc/self/mountinfo").is_file():
        raise RuntimeError("Linux procfs required")
    for line in Path("/proc/self/mountinfo").read_text().splitlines():
        check(line.split()[4].replace(r"\040", " "))
    for process in Path("/proc").glob("[0-9]*"):
        try:
            if process.stat().st_uid != os.geteuid():
                continue
        except OSError:
            continue
        for link in [process / "cwd", process / "exe", *(process / "fd").glob("*")]:
            try:
                check(os.readlink(link))
            except OSError:
                continue
        try:
            with (process / "maps").open(errors="replace") as maps:
                for row in maps:
                    parts = row.split(None, 5)
                    if len(parts) == 6:
                        check(parts[-1].rstrip())
        except OSError:
            continue


# Prefer assigning a shared inode to a published file or protected material
# over a tool-specific working copy or a disposable build cache.
BUCKETS = (
    "dist",
    "checkout",
    "toolchains",
    "cargo-home",
    "native",
    "archives",
    "outputs",
    "benchmarks",
    "history",
    "gpui",
    "qa",
    "other-target",
    "cargo-cache",
)


def bucket(relative):
    parts = relative.parts
    if parts[:1] == ("dist",):
        return "dist"
    if parts[:1] != ("target",):
        return "checkout"
    if len(parts) < 2:
        return "other-target"
    name = parts[1]
    if name in PROFILES:
        return "cargo-cache" if len(parts) > 2 and parts[2] in CACHES else "outputs"
    if name.startswith("bench-"):
        return "benchmarks"
    if name.startswith("iteration-"):
        return "history"
    return (
        name
        if name in ("archives", "toolchains", "native", "cargo-home", "gpui", "qa")
        else "other-target"
    )


def overview():
    """Measure allocated blocks once, without reading file contents or following links."""
    root = ROOT.stat()
    shared = {}
    directories = {(root.st_dev, root.st_ino)}
    counts = dict.fromkeys(BUCKETS, 0)
    counts["checkout"] = root.st_blocks * 512
    unavailable = duplicate_entries = 0

    def onerror(_error):
        nonlocal unavailable
        unavailable += 1

    for directory, children, files, fd in os.fwalk(
        ROOT, topdown=True, onerror=onerror, follow_symlinks=False
    ):
        relative = Path(directory).relative_to(ROOT)
        visit = []
        for name in children + files:
            try:
                info = os.stat(name, dir_fd=fd, follow_symlinks=False)
            except OSError:
                unavailable += 1
                continue
            if info.st_dev != root.st_dev:
                unavailable += 1
                continue
            key = (info.st_dev, info.st_ino)
            if stat.S_ISDIR(info.st_mode):
                if key in directories:
                    continue
                directories.add(key)
                visit.append(name)
            group = bucket(relative / name)
            size = info.st_blocks * 512
            if info.st_nlink > 1 and not stat.S_ISDIR(info.st_mode):
                if key in shared:
                    duplicate_entries += 1
                    group = min(group, shared[key][0], key=BUCKETS.index)
                shared[key] = group, size
            else:
                counts[group] += size
        children[:] = visit

    for group, size in shared.values():
        counts[group] += size
    return {
        "allocated_bytes": sum(counts.values()),
        "by_group": counts,
        "duplicate_entries": duplicate_entries,
        "unavailable_or_foreign_entries": unavailable,
        "free_bytes": shutil.disk_usage(ROOT).free,
        "pruned": False,
    }


def inventory(paths):
    result, links = {}, {}
    device = TARGET.stat().st_dev
    for directory in paths:
        count = files = 0
        stack = [directory]
        while stack:
            p = stack.pop()
            st = p.lstat()
            if st.st_dev != device or st.st_uid != os.geteuid():
                raise ValueError("Unexpected device or owner in " + str(p))
            if (
                p.name in {".git", "startup.order", "startup.pages", "settings.toml"}
                or p.suffix == ".draft"
            ):
                raise ValueError("Unexpected persistent data in " + str(p))
            if stat.S_ISDIR(st.st_mode):
                stack.extend(p.iterdir())
            elif stat.S_ISREG(st.st_mode) or stat.S_ISLNK(st.st_mode):
                files += 1
                if st.st_nlink > 1:
                    item = links.setdefault(
                        st.st_ino, [st.st_nlink, 0, 512 * st.st_blocks]
                    )
                    item[1] += 1
                    continue
            else:
                raise ValueError("Special file in " + str(p))
            count += st.st_blocks * 512
        result[str(directory.relative_to(ROOT))] = {
            "files": files,
            "unique_bytes": count,
        }
    shared = sum(size for total, matched, size in links.values() if total == matched)
    kept = sum(size for total, matched, size in links.values() if total != matched)
    return {
        "paths": result,
        "hardlink_bytes_with_all_links_selected": shared,
        "hardlink_bytes_retained_elsewhere": kept,
        "exclusive_bytes": sum(v["unique_bytes"] for v in result.values()) + shared,
    }


def trim_cargo(apply):
    check_root()
    paths = []
    with ExitStack() as locked:
        for name in PROFILES:
            profile = TARGET / name
            if not profile.exists():
                continue
            if (
                not profile.is_dir()
                or profile.resolve() != profile
                or not (profile / ".cargo-lock").is_file()
            ):
                raise ValueError("Expected an existing Cargo output directory: " + name)
            for marker in LOCKS:
                path = profile / marker
                if not path.exists():
                    continue
                if not stat.S_ISREG(path.lstat().st_mode):
                    raise ValueError("Unexpected Cargo lock type")
                if apply:
                    f = locked.enter_context(path.open("r+b"))
                    fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    fcntl.lockf(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
            for label in CACHES:
                cache = profile / label
                if cache.exists():
                    if not cache.is_dir() or cache.resolve() != cache:
                        raise ValueError("Unexpected Cargo cache: " + str(cache))
                    paths.append(cache)
        info = inventory(paths)
        info["before_free_bytes"] = shutil.disk_usage(TARGET).free
        info["pruned"] = False
        if apply and paths:
            if not shutil.rmtree.avoids_symlink_attacks:
                raise RuntimeError("Need fd-based directory removal")
            check_idle(paths)
            # Files created during the scan, including a newly appeared
            # recovery draft, must be reviewed before a destructive pass.
            if info["paths"] != inventory(paths)["paths"]:
                raise RuntimeError("Cargo cache changed during inspection")
            for cache in paths:
                if (
                    cache.resolve() != cache
                    or cache.name not in CACHES
                    or cache.parent.parent != TARGET
                ):
                    raise RuntimeError("Cache location changed")
                shutil.rmtree(cache)
                if cache.exists():
                    raise RuntimeError(f"Cache was not removed: {cache}")
            info["pruned"] = True
        info["after_free_bytes"] = shutil.disk_usage(TARGET).free
        return info


def test_caches():
    # These paths are created only by benchmarks/wayland.mjs with private
    # per-sample XDG_CACHE_HOME and VIOLET_FONT_CACHE values. Never use the
    # ambient paths from the user's environment.
    limit = time.time() - 3600
    expected = re.compile(
        r"driver/mesa_shader_cache/(?:index|[0-9a-f]{2}/[0-9a-f]{38,62})|violet/font-catalog-v1"
    )
    folders = re.compile(r"driver|driver/mesa_shader_cache(?:/[0-9a-f]{2})?|violet")
    for d in TARGET.glob("bench-??????"):
        if (
            not d.is_dir()
            or not re.fullmatch("bench-[A-Za-z0-9]{6}", d.name)
            or d.resolve() != d
        ):
            continue
        if not (d / "weston.log").is_file() or not (d / "results.json").is_file():
            continue
        for folder in d.iterdir():
            if not re.fullmatch(
                r"empty-cache-[a-zA-Z0-9]{6}|font-catalog-[0-9]+", folder.name
            ):
                continue
            if (
                folder.is_symlink()
                or not folder.is_dir()
                or folder.stat().st_mtime > limit
            ):
                continue
            found = False
            for item in folder.rglob("*"):
                rel = item.relative_to(folder).as_posix()
                info = item.lstat()
                if info.st_mtime > limit or info.st_uid != os.geteuid():
                    break
                if stat.S_ISDIR(info.st_mode) and folders.fullmatch(rel):
                    continue
                if not (
                    stat.S_ISREG(info.st_mode)
                    and info.st_nlink == 1
                    and expected.fullmatch(rel)
                ):
                    break
                found = True
            else:
                if found:
                    yield folder


DESKTOP = {
    "ime": (("committed.png", "cancelled.png"), ("mesa_shader_cache",)),
    "search": (("open.png", "folder.png", "review.png"), (".cache/mesa_shader_cache",)),
    "offline": (("checks.log", "both.png"), (".cache/mesa_shader_cache",)),
    "soak": (
        ("report.json",),
        ("50/.cache/mesa_shader_cache", "100/.cache/mesa_shader_cache"),
    ),
}


def desktop_caches():
    """Only Mesa caches in identifiable, idle smoke-test sandboxes."""
    qa = TARGET / "qa"
    if not qa.is_dir() or qa.resolve() != qa:
        return
    limit = time.time() - 3600
    device = TARGET.stat().st_dev

    def old_owned(p, directory=False):
        st = p.lstat()
        return (
            st.st_uid == os.geteuid()
            and st.st_dev == device
            and st.st_mtime <= limit
            and (
                stat.S_ISDIR(st.st_mode)
                if directory
                else stat.S_ISREG(st.st_mode) and st.st_nlink == 1
            )
        )

    for case in qa.iterdir():
        kind, _, suffix = case.name.rpartition("-")
        if kind not in DESKTOP or not re.fullmatch("[a-zA-Z0-9]{6}", suffix):
            continue
        markers, paths = DESKTOP[kind]
        if not old_owned(case, True) or any(
            not (case / marker).is_file() or not old_owned(case / marker)
            for marker in markers
        ):
            continue
        for name in paths:
            # Never visit recovery journals, other parts of .cache or the
            # user's XDG cache. Only delete a complete, known Mesa layout.
            cache = case / name
            if (
                cache.resolve() != cache
                or not cache.is_dir()
                or not old_owned(cache, True)
                or not (cache / "index").is_file()
            ):
                continue
            shader = False
            for item in cache.rglob("*"):
                rel = item.relative_to(cache).as_posix()
                if re.fullmatch("[0-9a-f]{2}", rel) and old_owned(item, True):
                    continue
                if not old_owned(item):
                    break
                if rel == "index" or (rel == "marker" and item.lstat().st_size == 0):
                    continue
                if not re.fullmatch("[0-9a-f]{2}/(?:[0-9a-f]{38}|[0-9a-f]{62})", rel):
                    break
                shader = True
            else:
                if shader:
                    yield cache


def trim_test_caches(apply, *, desktop=False):
    check_root()
    candidates = desktop_caches if desktop else test_caches
    selected = list(candidates())
    info = inventory(selected)
    summary = {
        "directories": len(selected),
        "bytes": info["exclusive_bytes"],
        "pruned": False,
    }
    if desktop:
        summary["paths"] = info["paths"]
    if apply and selected:
        if not shutil.rmtree.avoids_symlink_attacks:
            raise RuntimeError("Need fd-based removal")
        owners = (
            {TARGET / "qa" / p.relative_to(TARGET / "qa").parts[0] for p in selected}
            if desktop
            else selected
        )
        check_idle(owners)
        valid = set(candidates())
        if not set(selected).issubset(valid) or info != inventory(selected):
            raise RuntimeError("Cache set changed")
        for folder in selected:
            if folder.resolve() != folder:
                raise RuntimeError("Cache path changed")
            if desktop:
                if folder.name != "mesa_shader_cache" or not folder.is_relative_to(
                    TARGET / "qa"
                ):
                    raise RuntimeError("Unexpected desktop cache path")
            elif folder.parent.parent != TARGET:
                raise RuntimeError("Unexpected benchmark cache path")
            shutil.rmtree(folder)
        summary["pruned"] = True
    return summary


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--max-gib", type=float, help="Fail if --overview exceeds this project budget"
    )
    group = parser.add_mutually_exclusive_group()
    group.add_argument(
        "--overview",
        action="store_true",
        help="Read-only checkout total by category, one filesystem",
    )
    group.add_argument(
        "--test-caches",
        action="store_true",
        help="List completed private renderer caches",
    )
    group.add_argument(
        "--prune-test-caches",
        action="store_true",
        help="Remove only the listed renderer caches",
    )
    group.add_argument(
        "--desktop-caches",
        action="store_true",
        help="List private Mesa caches from completed Xvfb smoke tests",
    )
    group.add_argument(
        "--prune-desktop-caches",
        action="store_true",
        help="Remove only the listed Xvfb smoke-test Mesa caches",
    )
    group.add_argument(
        "--prune-cargo",
        action="store_true",
        help="Remove the four intermediate subdirectories only",
    )
    args = parser.parse_args()
    limit = args.max_gib
    if limit is not None and (
        not args.overview or not math.isfinite(limit) or limit <= 0
    ):
        parser.error("--max-gib requires --overview and a positive finite budget")
    if args.overview:
        result = overview()
        if limit is not None:
            result["limit_gib"] = limit
            result["within_budget"] = (
                result["allocated_bytes"] / 2**30 <= limit
                and not result["unavailable_or_foreign_entries"]
            )
    elif args.test_caches or args.prune_test_caches:
        result = trim_test_caches(args.prune_test_caches)
    elif args.desktop_caches or args.prune_desktop_caches:
        result = trim_test_caches(args.prune_desktop_caches, desktop=True)
    else:
        result = trim_cargo(args.prune_cargo)
    print(json.dumps(result, indent=2))
    if result.get("within_budget") is False:
        raise SystemExit(1)
