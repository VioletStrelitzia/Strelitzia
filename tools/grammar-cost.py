"""Alternate two generated C grammar trees on bounded, public editing fixtures."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

import gpui

SAMPLES = {
    "cpp": "tools/grammar-cost.c",
    "rust": "crates/violet-reader/src/pixels.rs",
    "latex": "docs/tex/paper.tex",
    "python": "tools/lab/desktop.py",
    "c": "tools/parser-equivalence.c",
    "bash": "tools/verify",
    "yaml": "docs/data/pipeline.yaml",
    "json": "docs/data/stations.json",
    "toml": "Cargo.toml",
}


def compile_programs(root, work, names):
    work.mkdir()
    runtime = root / "tree-sitter"
    cc = [os.environ.get("CC", "cc"), "-std=c11", "-D_DEFAULT_SOURCE", "-Os",
          "-I", runtime / "include", "-I", runtime / "src"]
    obj = work / "runtime.o"
    subprocess.run([*cc, "-c", runtime / "src/lib.c", "-o", obj], check=True)
    paths = {}
    for pkg in json.loads((root / "grammars.json").read_text("utf-8")):
        if not any(pkg.removesuffix("-ng").endswith("-" + lang) for lang in names):
            continue
        src = root / pkg / "src"
        lang, = re.findall(r"TSLanguage \*tree_sitter_([a-z0-9_]+)\(void\)",
                           (src / "parser.c").read_text("utf-8"))
        runner = work / lang
        subprocess.run(
            [*cc, "-I", src, f"-DGRAMMAR=tree_sitter_{lang}", "tools/grammar-cost.c", obj,
             src / "parser.c", *sorted(src.glob("scanner.c")), "-lm", "-o", runner],
            check=True,
        )
        paths[lang] = runner
    if set(paths) != set(names):
        raise ValueError("Missing grammar")
    return paths


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("control", type=Path, help="Trusted generated tree for the previous version")
    cli.add_argument("--languages", nargs="+", choices=SAMPLES, default=["cpp", "latex", "rust"])
    cli.add_argument("--pairs", type=int, choices=[2, 4, 6], default=2)
    args = cli.parse_args()
    candidate = gpui.prepare().parent
    if candidate.samefile(args.control):
        raise ValueError("Expected distinct generated trees")
    with tempfile.TemporaryDirectory() as tmp:
        programs = {side: compile_programs(root, Path(tmp) / side, args.languages)
                    for side, root in [("A", args.control), ("B", candidate)]}
        for lang in args.languages:
            data = Path(SAMPLES[lang]).read_bytes()
            if not 0 < len(data) < 32768:
                raise ValueError("Review input size")
            repeat = max(1, 24576 // (len(data) + 5))
            if lang == "json":
                data = b"[" + b",\n".join([data] * repeat) + b"]\n"
            elif lang == "yaml":
                data = (b"---\n" + data + b"\n") * repeat
            else:
                data = (data + b"\n") * repeat
            obs = []
            for arm in "ABBA" * (args.pairs // 2):
                result = subprocess.check_output([programs[arm][lang]], input=data, timeout=8)
                obs.append({"arm": arm, **json.loads(result)})
            if len({(r["check"], r["emitted"]) for r in obs}) != 1:
                raise ValueError("Control and candidate disagree")
            record = dict(language=lang, bytes=len(data), input=SAMPLES[lang],
                          sha256=hashlib.sha256(data).hexdigest(), samples=obs)
            print(json.dumps(record), flush=True)


if __name__ == "__main__":
    main()
