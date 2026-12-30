"""Omit unused desktop integrations in the Linux distribution only.

Violet uses GPUI for portals, appearance, accessibility, power and input.
There is no Violet keyring consumer or system notification producer. Avoid
linking the second D-Bus stack through those two Linux platform methods.
"""

import json
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
from collections import Counter
from hashlib import sha256
from pathlib import Path


def graph(lock):
    # A retained dependency may lose features, but must never switch to
    # another version from elsewhere in the lock.
    parsed = tomllib.loads(lock)
    if parsed["version"] != 4:
        raise ValueError("Unexpected generated lock format")
    packages = parsed["package"]
    counts = Counter(p["name"] for p in packages)
    nodes = {}
    for p in packages:
        key = p["name"] if counts[p["name"]] == 1 else f"{p['name']} {p['version']}"
        nodes[key] = tuple(p.get(k) for k in ("name", "version", "source", "checksum"))
    if len(nodes) != len(packages):
        raise ValueError("Ambiguous locked dependencies")
    return {
        node: {nodes[dep] for dep in p.get("dependencies", [])}
        for node, p in zip(nodes.values(), packages, strict=True)
    }


def check_subset(before, after):
    current = graph(after)
    if any(key[0] in ("oo7", "notify-rust") for key in current):
        raise ValueError("Unused platform services remain enabled")
    original = graph(before)
    for key, edges in current.items():
        if key not in original or not edges.issubset(original[key]):
            raise ValueError(f"Unpinned dependency in Linux profile: {key[0]}")


def prepare(config):
    patch = Path(__file__).with_name("desktop.patch").read_bytes()
    wsi = (
        Path(__file__).with_name("wsi.patch").read_bytes()
        if os.getenv("VIOLET_WSI_BUILD") == "1"
        else b""
    )
    key = sha256(patch + wsi + Path(__file__).read_bytes() + config.read_bytes()).hexdigest()[:16]
    dest = config.parent / ("desktop-" + key)
    target = dest / "config.toml"
    if target.is_file():
        return target
    original = config.read_text(encoding="utf-8")
    opts = tomllib.loads(original)
    platform = Path(opts["patch"]["crates-io"]["gpui_platform_linux"]["path"])
    lock = Path(opts["resolver"]["lockfile-path"])
    if platform.name != "gpui_platform_linux" or not platform.is_relative_to(
        Path("target/gpui").resolve()
    ):
        raise ValueError("Only stage the verified GPUI platform copy")
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        stage = Path(tmp)
        changes = {platform: patch}
        if wsi:
            backend = Path(opts["patch"]["crates-io"]["wgpu-hal"]["path"])
            if backend != platform.parent / "wgpu-hal":
                raise ValueError("Expected the pinned WGPU backend")
            changes[backend] = wsi
        for directory, payload in changes.items():
            copy = stage / directory.name
            shutil.copytree(directory, copy)
            subprocess.run(
                ["patch", "-p1", "--batch", "--fuzz=0", "--silent"],
                input=payload,
                cwd=copy,
                stdout=sys.stderr,
                check=True,
            )

        def settings(base):
            updated = original
            for file in [*changes, lock]:
                value = json.dumps(str(file))
                if updated.count(value) != 1:
                    raise ValueError("Unexpected GPUI override")
                updated = updated.replace(value, json.dumps(str(base / file.name)))
            (stage / "config.toml").write_text(updated, encoding="utf-8")

        # Cargo removes unused edges only in the disposable lock. Check
        # the result before enabling it for the --locked release build.
        settings(stage)
        shutil.copyfile(lock, stage / "Cargo.lock")
        subprocess.run(
            [
                "cargo",
                "--config",
                str(stage / "config.toml"),
                "tree",
                "--offline",
                "-p",
                "violet-app",
                "--edges",
                "normal",
            ],
            stdout=subprocess.DEVNULL,
            check=True,
        )
        check_subset(lock.read_text(encoding="utf-8"), (stage / "Cargo.lock").read_text(encoding="utf-8"))
        settings(dest)
        try:
            stage.rename(dest)
        except OSError:
            if not target.is_file():
                raise
    return target


if __name__ == "__main__":
    print(prepare(Path(sys.argv[1])))
