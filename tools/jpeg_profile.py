"""Unify JPEG reader types across image, TIFF and SVG without changing codecs."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

from page_profile import archive_copy


def prepare(config):
    patch = Path(__file__).with_name("jpeg.patch").read_bytes().replace(b"\r\n", b"\n")
    original = config.read_text(encoding="utf-8")
    settings = tomllib.loads(original)
    lock = Path(settings["resolver"]["lockfile-path"])
    body = lock.read_text(encoding="utf-8")
    key = hashlib.sha256(patch + original.encode() + body.encode() + Path(__file__).read_bytes())
    out = config.parent / ("jpeg-" + key.hexdigest()[:16])
    result = out / "config.toml"
    if result.is_file():
        return result
    home = Path(os.getenv("CARGO_HOME", Path.home() / ".cargo"))
    if original.count(json.dumps(str(lock))) != 1:
        raise ValueError("Unexpected lock path in the image profile")
    with tempfile.TemporaryDirectory(dir=config.parent) as tmp:
        stage = Path(tmp)
        changed = original.replace(json.dumps(str(lock)), json.dumps(str(out / "Cargo.lock")))
        for name in ("resvg", "tiff", "image", "zune-jpeg"):
            body = archive_copy(stage, home / "registry/cache", body, name)
            destination = json.dumps(str(out / name))
            changed = changed.replace("[patch.crates-io]\n",
                                      f"[patch.crates-io]\n{name}.path = {destination}\n")
        subprocess.run(
            ["git", "apply", "--whitespace=nowarn"], input=patch, cwd=stage, check=True,
            env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(config.parent)),
        )
        if not {"tiff", "resvg", "image", "zune-jpeg"} <= tomllib.loads(changed)["patch"]["crates-io"].keys():
            raise ValueError("Missing JPEG adapters")
        (stage / "Cargo.lock").write_text(body, encoding="utf-8", newline="\n")
        (stage / "config.toml").write_text(changed, encoding="utf-8", newline="\n")
        try:
            stage.rename(out)
        except OSError:
            if not result.is_file():
                raise
    return result


if __name__ == "__main__":
    print(prepare(Path(sys.argv[1])))
