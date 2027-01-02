"""Pin the relative paths of regenerated Cargo patch sources for a release.

Cargo uses source identities when naming code-generation units. A private cache
ID can therefore change the linked image even after absolute paths are removed.
This module runs only in the private tree created by reproduce.py.
"""

import hashlib
import json
import os
import shutil
import tomllib
from pathlib import Path


def checksum(file):
    with file.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def local(root, path):
    if path.resolve() != path or not path.is_relative_to(root) or path == root:
        raise ValueError(f"Expected an unlinked child of {root}")
    return path.relative_to(root).as_posix()


def tree_hash(directory):
    """Check file names and bytes, ignoring extraction order and ownership."""
    digest = hashlib.sha256()
    for p in sorted(directory.rglob("*")):
        if p.is_symlink() or not (p.is_file() or p.is_dir()):
            raise ValueError("Unexpected entry in a dependency source")
        if p.is_file():
            digest.update(p.relative_to(directory).as_posix().encode() + b"\0")
            digest.update(bytes.fromhex(checksum(p)))
    return digest.hexdigest()


def describe(root, target, config):
    """Capture only generated, project-relative paths. No developer home paths."""
    options = tomllib.loads(config.read_text("utf-8"))
    lock = Path(options["resolver"]["lockfile-path"])
    patches = {}
    for name, spec in options["patch"]["crates-io"].items():
        folder = Path(spec["path"])
        relative = local(root / "target", folder)
        if not (folder / "Cargo.toml").is_file():
            raise ValueError(f"Missing Cargo manifest for {name}")
        patches[name] = {"path": relative, "sha256": tree_hash(folder)}
    return {
        "target": local(root, target),
        "cargo_lock": checksum(root / "Cargo.lock"),
        "generated_lock": checksum(lock),
        "patches": patches,
    }


def arrange(root, target, config, recorded):
    """Map verified crate sources to the old Cargo-visible paths in an empty tree."""
    observed = describe(root, target, config)
    if any(
        observed[k] != recorded[k] for k in ("target", "cargo_lock", "generated_lock")
    ):
        raise ValueError("Wrong Cargo inputs or target layout")
    fresh = observed["patches"]
    pins = recorded["patches"]
    if fresh.keys() != pins.keys():
        raise ValueError("Different dependency overrides")
    base = root / "target"
    moves = {}
    for name, entry in fresh.items():
        old = pins[name]
        src = base / entry["path"]
        dest = base / old["path"]
        if local(base, dest) != old["path"] or dest.name != src.name:
            raise ValueError("Unexpected replay destination")
        if entry["sha256"] != old["sha256"]:
            raise ValueError(f"Regenerated source differs for {name}")
        if src == dest:
            continue
        if dest.exists() or dest in moves.values():
            raise FileExistsError(dest)
        moves[src] = dest
    # Do not rename a directory while its generator is still using it.
    # Only the final generated [patch] entries are rewritten. There is no
    # override for source content, checksums or compiled program bytes.
    text = config.read_text("utf-8")
    for src, dest in moves.items():
        before = json.dumps(str(src))
        if text.count(before) != 1:
            raise ValueError("Expected one absolute path per generated crate")
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copytree(src, dest, copy_function=os.link)
        text = text.replace(before, json.dumps(str(dest)))
    config.write_text(text, encoding="utf-8")
    if describe(root, target, config) != recorded:
        raise ValueError("Release input verification failed")


def prepare(root, platform, target, recorded):
    """Stage precisely the dependencies used by the offline release builders."""
    import rope_profile

    registry = Path(os.environ["CARGO_HOME"]) / "registry/cache"
    if platform == "windows":
        from windows import build

        base = build.prepare(target, registry)
    else:
        import gpui

        base = gpui.prepare()
    config = rope_profile.tune(base, registry, 1024, True)
    if platform == "linux":
        import desktop_profile

        config = desktop_profile.prepare(config)
    import page_profile

    config = page_profile.prepare(config, windows=platform == "windows")
    if platform == "linux":
        import font_profile

        config = font_profile.prepare(config)
    import jpeg_profile

    config = jpeg_profile.prepare(config)
    arrange(root, target, config, recorded)


if __name__ == "__main__":
    import sys

    root = Path(__file__).resolve().parents[1]
    if root != Path.cwd() or not (root / ".violet-replay").is_file():
        raise SystemExit("Use tools/reproduce.py to create a private checkout")
    layout = json.loads((root / "tools/release-layout.json").read_bytes())
    platform = sys.argv[1]
    prepare(root, platform, Path(os.environ["CARGO_TARGET_DIR"]), layout[platform])
