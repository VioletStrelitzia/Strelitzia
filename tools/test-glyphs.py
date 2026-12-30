"""Check Linux glyph rasterization against a separate synchronous renderer.

Run from the checkout after "sh tools/verify packed". Reuse the exact
production dependencies named by Cargo, never a guessed target filename.
"""

import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LIBRARIES = ("gpui", "gpui_renderer_wgpu")


def compiler_flags(data):
    libraries = {}
    paths = set()
    for line in data.splitlines():
        obj = json.loads(line)
        if obj.get("reason") != "compiler-artifact":
            continue
        for name in obj["filenames"]:
            p = Path(name)
            if p.suffix not in {".rlib", ".so"}:
                continue
            paths.add(p.parent)
            dep = obj["target"]["name"]
            if (
                p.suffix == ".rlib"
                and dep in LIBRARIES
                and libraries.setdefault(dep, p) != p
            ):
                raise ValueError(f"Ambiguous renderer dependency: {dep}")
    if set(libraries) != set(LIBRARIES):
        raise ValueError("Build the tuned Linux renderer first")
    return [
        *(f"--extern={key}={value}" for key, value in sorted(libraries.items())),
        *(f"-Ldependency={p}" for p in sorted(paths)),
    ]


def build():
    flags = dict(
        os.environ,
        VIOLET_RELEASE="1",
        VIOLET_TUNED_GPUI="1",
        CARGO_PROFILE_RELEASE_OPT_LEVEL="s",
        CARGO_PROFILE_RELEASE_LTO="thin",
    )
    manifest = subprocess.check_output(
        [
            "sh",
            "tools/cargo-local",
            "test",
            "--workspace",
            "--locked",
            "--release",
            "--offline",
            "--no-run",
            "--message-format=json-render-diagnostics",
        ],
        cwd=ROOT,
        env=flags,
    )
    with tempfile.TemporaryDirectory(prefix="violet-masks-") as temp:
        exe = Path(temp) / "glyph-check"
        flags["LIBRARY_PATH"] = os.pathsep.join(
            filter(None, [str(ROOT / "target/native"), flags.get("LIBRARY_PATH")])
        )
        subprocess.run(
            [
                flags.get("RUSTC", "rustc"),
                "--edition",
                "2024",
                "-Dwarnings",
                "-C",
                "opt-level=2",
                *compiler_flags(manifest),
                "tools/test-glyphs.rs",
                "-o",
                exe,
            ],
            cwd=ROOT,
            env=flags,
            check=True,
        )
        result = subprocess.run(
            [exe],
            cwd=ROOT,
            env=dict(flags, VIOLET_GLYPH_TRACE="1"),
            text=True,
            stderr=subprocess.PIPE,
            check=False,
            timeout=60,
        )
        if result.returncode:
            raise RuntimeError(result.stderr[-1200:])
        batches = re.findall(r"violet-glyph ready=(\d+) bytes=(\d+)", result.stderr)
        hits = result.stderr.count("violet-glyph hit")
        if (
            not hits
            or not batches
            or any(int(n) > 96 or int(b) > 128 * 1024 for n, b in batches)
        ):
            raise ValueError("Missing or oversized glyph batch")
        print(f"Verified {len(batches)} mask batches and {hits} background hits")


if __name__ == "__main__":
    build()
