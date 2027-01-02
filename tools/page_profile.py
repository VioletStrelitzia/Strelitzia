"""Pair GPUI's explicit Gray8 image type with the host's image shader.

Compose with the application build profiles or use just these two patched
packages in native CI. Never change a registry source or the workspace lock.
"""
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent


def archive_copy(stage, registry, lock, name):
    pkg, = (item for item in tomllib.loads(lock)["package"] if item["name"] == name)
    directory = f"{name}-{pkg['version']}"
    source = next(
        (p for p in registry.glob(f"*/{directory}.crate")
         if hashlib.sha256(p.read_bytes()).hexdigest() == pkg["checksum"]),
        None,
    )
    if source is None:
        raise ValueError(f"Missing verified {directory} archive")
    record = "".join(f'{key} = "{pkg[key]}"\n' for key in ("name", "version", "source", "checksum"))
    if lock.count(record) != 1:
        raise ValueError(f"Unexpected lock record for {name}")
    with tarfile.open(source) as package:
        package.extractall(stage, filter="data")
    (stage / directory).rename(stage / name)
    return lock.replace(record, record.split("source = ")[0])


def prepare(config=None, *, windows=False):
    if config is not None and windows and os.getenv("GPUI_SHADERS_DIR"):
        # A precompiled shader directory may implement the original color
        # contract. Never send single-channel images to an unknown shader.
        return config
    renderer = "gpui_renderer_d3d11" if windows else "gpui_renderer_wgpu"
    shader = "windows/gray-d3d.patch" if windows else "gray-wgpu.patch"
    names = ["gray-image.patch", shader]
    if not windows:
        names.append("upload.patch")
    patches = [(TOOLS / name).read_bytes().replace(b"\r\n", b"\n") for name in names]
    home = Path(os.getenv("CARGO_HOME", Path.home() / ".cargo"))
    if config is None:
        cache = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve()
        cache.mkdir(parents=True, exist_ok=True)
        lock = ROOT / "Cargo.lock"
        original = f'[resolver]\nlockfile-path = {json.dumps(str(lock))}\n[patch.crates-io]\n'
    else:
        cache = config.resolve().parent
        original = config.read_text(encoding="utf-8")
        lock = Path(tomllib.loads(original)["resolver"]["lockfile-path"])
    settings = tomllib.loads(original)
    body = lock.read_text(encoding="utf-8")
    key = hashlib.sha256(b"".join(patches) + original.encode() + body.encode() + Path(__file__).read_bytes()).hexdigest()
    out = cache / ("surface-" + key[:20])
    result = out / "config.toml"
    if result.is_file():
        return result
    with tempfile.TemporaryDirectory(dir=cache) as tmp:
        stage = Path(tmp)
        changed = original.replace(json.dumps(str(lock)), json.dumps(str(out / "Cargo.lock")))
        for name in ("gpui", renderer):
            value = settings["patch"]["crates-io"].get(name)
            destination = json.dumps(str(out / name))
            if value is None:
                body = archive_copy(stage, home / "registry/cache", body, name)
                changed = changed.replace("[patch.crates-io]\n",
                                          f"[patch.crates-io]\n{name}.path = {destination}\n")
            else:
                source = Path(value["path"])
                if source.name != name or changed.count(json.dumps(str(source))) != 1:
                    raise ValueError("Unexpected renderer source")
                shutil.copytree(source, stage / name)
                changed = changed.replace(json.dumps(str(source)), destination)
        for patch in patches:
            subprocess.run(
                ["git", "apply", "--whitespace=nowarn"],
                input=patch, cwd=stage, check=True,
                env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(cache)),
            )
        option = 'VIOLET_GRAY_IMAGES = "1"\n'
        if "env" in settings:
            changed = changed.replace("[env]\n", "[env]\n" + option)
        else:
            changed = "[env]\n" + option + changed
        assert tomllib.loads(changed)["env"]["VIOLET_GRAY_IMAGES"] == "1"
        (stage / "config.toml").write_text(changed, encoding="utf-8", newline="\n")
        (stage / "Cargo.lock").write_text(body, encoding="utf-8", newline="\n")
        try:
            stage.rename(out)
        except OSError:
            if not result.is_file():
                raise
    return result


if __name__ == "__main__":
    print(prepare(Path(sys.argv[1])))
