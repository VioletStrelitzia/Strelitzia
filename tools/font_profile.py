"""Share the already locked text and SVG font stack in the tuned Linux build."""

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

from desktop_profile import graph
from page_profile import ROOT, archive_copy

# Cargo may remove unused edges. The only allowed replacements are between
# these exact consumers and packages already present in the verified graph.
SWAPS = {
    ("cosmic-text", "0.19.0"): {
        ("harfrust", "0.5.2"): ("harfrust", "0.12.0"),
        ("skrifa", "0.40.0"): ("skrifa", "0.44.0"),
    },
    ("swash", "0.2.11"): {("skrifa", "0.50.0"): ("skrifa", "0.44.0")},
    ("usvg", "0.49.0"): {("fontdb", "0.24.0"): ("fontdb", "0.23.0")},
}


def verify(original, updated):
    before, after = graph(original), graph(updated)
    names = {node[:2]: node for node in before}
    if len(names) != len(before):
        raise ValueError("Ambiguous font package sources")
    for consumer, edges in after.items():
        if consumer not in before:
            raise ValueError(f"Unverified package in font profile: {consumer[:2]}")
        swaps = SWAPS.get(consumer[:2], {})
        expected = {names[swaps[e[:2]]] if e[:2] in swaps else e for e in before[consumer]}
        if not edges <= expected or (swaps and edges != expected):
            raise ValueError(f"Unexpected dependency of {consumer[:2]}")
    for consumer, swaps in SWAPS.items():
        if names[consumer] not in after:
            raise ValueError(f"Missing consumer {consumer}")
        for old, new in swaps.items():
            if names[old] in after or names[new] not in after[names[consumer]]:
                raise ValueError(f"Missing font substitution {old}")


def prepare(config):
    original = config.read_text(encoding="utf-8")
    settings = tomllib.loads(original)
    source = Path(settings["patch"]["crates-io"]["cosmic-text"]["path"])
    lock = Path(settings["resolver"]["lockfile-path"])
    if source.name != "cosmic-text" or not source.is_relative_to(ROOT / "target/gpui"):
        raise ValueError("Expected the GPUI copy of cosmic-text")
    patch = Path(__file__).with_name("shaping.patch").read_bytes()
    body = lock.read_text(encoding="utf-8")
    key = hashlib.sha256(original.encode() + body.encode() + patch + Path(__file__).read_bytes())
    dest = config.parent / ("shaping-" + key.hexdigest()[:16])
    output = dest / "config.toml"
    if output.is_file():
        return output
    registry = Path(os.getenv("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    with tempfile.TemporaryDirectory(dir=config.parent) as tmp:
        stage = Path(tmp)
        shutil.copytree(source, stage / source.name)
        # Archive verification removes only usvg's registry source fields
        # before applying the patch. The repository Cargo.lock stays intact.
        baseline = archive_copy(stage, registry, body, "usvg")
        subprocess.run(
            ["git", "apply", "--whitespace=nowarn"], input=patch, cwd=stage, check=True,
            env=dict(os.environ, GIT_CEILING_DIRECTORIES=str(config.parent)),
        )

        def write_settings(base):
            data = original
            for path in [source, lock]:
                old = json.dumps(str(path))
                if data.count(old) != 1:
                    raise ValueError("Unexpected Linux profile")
                data = data.replace(old, json.dumps(str(base / path.name)))
            data = data.replace("[patch.crates-io]\n",
                                f'[patch.crates-io]\nusvg.path = {json.dumps(str(base / "usvg"))}\n')
            (stage / "config.toml").write_text(data, encoding="utf-8")

        # Swash accepts a range. Ask Cargo to keep the compatible version
        # used by both other consumers, then require the exact graph above.
        write_settings(stage)
        chosen = baseline.replace('"skrifa 0.50.0"', '"skrifa 0.44.0"')
        candidate = stage / "Cargo.lock"
        candidate.write_text(chosen, encoding="utf-8")
        subprocess.run(
            ["cargo", "--config", stage / "config.toml", "tree", "--offline",
             "-p", "violet-app", "--edges", "normal"],
            stdout=subprocess.DEVNULL, check=True, cwd=ROOT,
        )
        verify(baseline, candidate.read_text(encoding="utf-8"))
        write_settings(dest)
        try:
            stage.rename(dest)
        except OSError:
            if not output.is_file():
                raise
    return output


if __name__ == "__main__":
    print(prepare(Path(sys.argv[1])))
