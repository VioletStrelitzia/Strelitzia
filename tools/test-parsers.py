"""Compare complete and incremental syntax trees, recovery, lookahead and next states."""

import hashlib
import json
import os
import re
import subprocess
import tarfile
import tempfile
import tomllib
from pathlib import Path

import gpui

CASES = {
    "bash": ('echo "武汉 🪶"\n', "if true; then\n", "if true; then\n echo 2\nfi\n"),
    "c": ("int main(void){return 1;}\n", "int f( {\n", "int f(int n){return n+1;}\r\n"),
    "cpp": ("class S{ int x; };\n", "class S{ int x;\n", "class S{\n int y;\n};\n"),
    "json": ('{"k":"武汉 🪶","x":1}', '{"k":"武汉 🪶","x":[}', '{"k":"武汉 🪶","x":[1,2]}'),
    "latex": (r"\section{Main}", r"\section{Main", r"\section{Main $P(x,y)$}"),
    "python": ("def a():\n    return '武汉'\n", "def a(:\n    return 1\n", "def a(b):\n    return b*2\n"),
    "rust": ("fn a() { let a = 1; }\n", "fn a( { let a = ;", 'fn a() { let a = "字"; }\n'),
    "toml": ('[title]\r\nname = "物理"\r\n', '[title\nname = "x"\n', '[title]\nname = ["物理"]\n'),
    "yaml": ("a: [1, 2]\n", "a: [1, 2\n", "a:\n  - 1\n  - 2\n"),
}


def restore(root, names):
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    lock = tomllib.loads(Path("Cargo.lock").read_text())["package"]
    for name in names:
        (pkg,) = [p for p in lock if p["name"] == name]
        key = name + "-" + pkg["version"]
        path = next(
            p
            for p in cache.glob("*/" + key + ".crate")
            if hashlib.sha256(p.read_bytes()).hexdigest() == pkg["checksum"]
        )
        with tarfile.open(path) as archive:
            archive.extractall(root, filter="data")
        (root / key).rename(root / name)


def probe(root, work, names):
    runtime = root / "tree-sitter"
    cc = [os.environ.get("CC", "cc"), "-std=c11", "-D_DEFAULT_SOURCE", "-O0", "-I", runtime / "include"]
    subprocess.run(
        [*cc, "-c", runtime / "src/lib.c", "-I", runtime / "src", "-o", work / "runtime.o"], check=True
    )
    results = {}
    for name in names:
        src = root / name / "src"
        (symbol,) = re.findall(
            r"TSLanguage \*tree_sitter_([a-z0-9_]+)\(void\)", (src / "parser.c").read_text()
        )
        runner = work / (symbol + "-check")
        subprocess.run(
            [
                *cc,
                "-I",
                src,
                "-DGRAMMAR=tree_sitter_" + symbol,
                "tools/parser-equivalence.c",
                work / "runtime.o",
                src / "parser.c",
                *src.glob("scanner.c"),
                "-lm",
                "-o",
                runner,
            ],
            check=True,
        )
        a, b, c = CASES[symbol]
        out = subprocess.check_output([runner, a, b, c, a], timeout=15)
        states, lookaheads = map(int, out.splitlines()[-1].split())
        results[symbol] = {
            "states": states,
            "lookaheads": lookaheads,
            "digest": hashlib.sha256(out).hexdigest(),
        }
    return results


if __name__ == "__main__":
    packed = gpui.prepare().parent
    names = list(json.loads((packed / "grammars.json").read_bytes()))
    with tempfile.TemporaryDirectory(prefix="violet-parser-") as tmp:
        work = Path(tmp)
        unmodified = work / "original"
        restore(unmodified, ["tree-sitter", *names])
        before = probe(unmodified, work, names)
        after = probe(packed, work, names)
        if before != after or set(before) != set(CASES):
            raise ValueError("Parser behavior changed")
        print(json.dumps(after, indent=2, sort_keys=True))
