"""Check the compiled dependency choices for both Linux editions without linking."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib

import font_profile
import gpui
import page_profile

ROOT = Path(__file__).resolve().parents[1]
EXPECTED = {
    "cosmic-text": "0.19.0",
    "swash": "0.2.11",
    "usvg": "0.49.0",
    "harfrust": "0.12.0",
    "read-fonts": "0.41.0",
    "skrifa": "0.44.0",
    "font-types": "0.12.7",
    "fontdb": "0.23.0",
}


def main():
    if not sys.platform.startswith("linux"):
        raise ValueError("The shared shaping profile is Linux-only")
    os.chdir(ROOT)
    pristine = (ROOT / "Cargo.lock").read_bytes()
    source = page_profile.prepare(gpui.prepare())
    config = font_profile.prepare(source)
    before = (source.parent / "Cargo.lock").read_text("utf-8")
    home = Path(os.getenv("CARGO_HOME", Path.home() / ".cargo"))
    with tempfile.TemporaryDirectory() as tmp:
        before = page_profile.archive_copy(Path(tmp), home / "registry/cache", before, "usvg")
    after = (config.parent / "Cargo.lock").read_text("utf-8")
    font_profile.verify(before, after)
    # Unknown sources and incidental upgrades must fail even for a warm cache.
    checksum, = (p["checksum"] for p in tomllib.loads(after)["package"] if p["name"] == "skrifa")
    try:
        font_profile.verify(before, after.replace(checksum, "0" * 64))
    except ValueError:
        pass
    else:
        raise ValueError("Unpinned font source accepted")
    for edition in ("full", "lite"):
        extra = ["--features", "full"] if edition == "full" else []
        tree = subprocess.check_output(
            ["cargo", "--config", config, "tree", "--locked", "--offline", "-e", "normal",
             "--prefix", "none", "--no-default-features", "-p", "violet-app", *extra],
            text=True,
        )
        observed = {(v[0], v[1][1:]) for line in tree.splitlines()
                    if len(v := line.split()) >= 2 and v[0] in EXPECTED}
        if observed != set(EXPECTED.items()):
            raise ValueError(f"Wrong {edition} font graph: {observed}")
        print(edition, len(observed), "distinct font packages")
    if (ROOT / "Cargo.lock").read_bytes() != pristine:
        raise ValueError("Changed repository lockfile")


if __name__ == "__main__":
    main()
