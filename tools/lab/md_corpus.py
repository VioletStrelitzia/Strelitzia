"""Offline test inputs. Only the input strings from the checksum-pinned crate are used."""

import hashlib
import io
import os
import random
import re
import tarfile
from pathlib import Path

from .build import ROOT, environment

SUITES = {
    "spec": 652,
    "gfm_table": 9,
    "gfm_tasklist": 2,
    "gfm_strikethrough": 3,
    "table": 28,
    "footnotes": 26,
    "strikethrough": 15,
    "math": 47,
    "wikilinks": 24,
    "regression": 212,
}
CASES = [
    "**说明。**例如，这是一个段落。\n\n- [ ] 第一点\n- [x] 第二点\n",
    "## 标题 *格式*\r\n\r\n链接 [[笔记#标题|例]] 和 [引用](a.md)。\r\n",
    "文字 $P(x,y)$ 与 \\(x^2\\) 和 `a**`\n\n$$x+y$$\n",
    "```mermaid\ngraph LR\nA-->B\n```\n",
    "| 甲 | 乙 |\n|---|:---:|\n| `a` | [引用][book] |\n\n[book]: target.md\n",
    "甲[^a]\n\n[^a]: 脚注\n\n> 观察\n> 方法\n",
    "# 摘要\n\n[原文](@books/章.pdf#page=7&mark=0000000000000001)\n",
    "plain\na soft break\n\n- first\n\n- two\n\n    nested\n",
    "\ufeff👩🏽‍🔬 e\u0301 🐦‍🔥 كلمة 简体字\r\n\r\n~~~text\r\n**literal**\r\n~~~",
    "inline **strong [label](dest) and `code`** _em_ ~~strike~~",
    "中文 **内容。**后文\n\n# 标题\n\n± $a$ 中文\n",
    "<div>\n*raw*\n</div>\n\n\\**escaped。**后文\n",
]


# Keep the edit seed templates unchanged when adding newly reduced regressions.
GUARDS = [
    # Leaving a table requires a container prefix, including between keystrokes.
    "> A|B\n> -|-\n> 左|右\n正文 [[位置|回跳]]\n",
    "> > A|B\n> > -|-\n> > 甲\n> 外层\n",
    "- A|B\n  -|-\n  甲|乙\n段落\n",
    "1. A|B\n   -|-\n   单格\n[返回](note.md)\n",
    "> - A|B\n>   -|-\n>   单格\n随后\n",
    "- > A|B\n  > -|-\n  > 甲\n随后\n",
    "> 段落\r\n> \r\n> **说明。**正文 [原文](note.md)\r\n> \r\n> 末行\r\n",
    "[[x![d|dog](p)]]\n",
    "[[`foo|xx`*ok*]]\n",
    "## 标题\n\n- [x] 任务\n  > 一行\n\n> - a\n> > b\n",
    "甲\r\n\r\n|列|公式|\r\n|--|--|\r\n|正文|$P(x,y)$|\r\n",
    "[^a]: * a\n    - b\n\n引用[^a]\n",
    "\n".join(
        [
            "# 表格与引用",
            "",
            "|甲|乙|",
            "|--|--|",
            *(["|[例](x)|[甲][outside]|"] * 130),
            "",
            "[outside]: book.md",
        ]
    ),
]


# Data only. The retired parser is absent from the lockfile and is never
# installed, compiled or executed here. Read only the named test members.
ARCHIVE = "pulldown-cmark-0.13.6"
SHA = "3db2be46835f013dd3f4fa7f5f7402c537787b54ebb6fe2b94bbdd7e2669bb7b"


def locked_archive(fetch=False):
    cache = (
        Path(environment().get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    )
    local = ROOT / "target/lab/fixtures" / (ARCHIVE + ".crate")
    for file in [local, *cache.glob("*/" + ARCHIVE + ".crate")]:
        if file.is_file():
            data = file.read_bytes()
            if hashlib.sha256(data).hexdigest() == SHA:
                return ARCHIVE, data
    if not fetch:
        raise RuntimeError(
            "Missing verified test input. Run tools/dev.py md-diff --fetch-inputs."
        )
    from urllib.request import urlopen
    from tempfile import NamedTemporaryFile

    with urlopen(
        f"https://static.crates.io/crates/pulldown-cmark/{ARCHIVE}.crate", timeout=15
    ) as response:
        data = response.read(2 << 20)
    if hashlib.sha256(data).hexdigest() != SHA:
        raise ValueError("Unexpected test archive digest")
    local.parent.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(dir=local.parent, delete=False) as tmp:
        tmp.write(data)
    os.replace(tmp.name, local)
    return ARCHIVE, data


def upstream():
    stem, data = locked_archive()
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as t:
        for name, n in SUITES.items():
            blob = t.extractfile(f"{stem}/tests/suite/{name}.rs").read().decode()
            rows = re.findall(
                r'fn (\w+)\(\)\s*\{\s*let original = r##"(.*?)"##;', blob, re.DOTALL
            )
            if len(rows) != n:
                raise ValueError(f"{name}: parsed {len(rows)} of {n} inputs")
            for key, s in rows:
                yield key, {"text": s}


def edits(idx, count):
    r = random.Random(idx)
    s = (
        CASES[idx % len(CASES)]
        + "\n\n"
        + CASES[(idx + 3) % len(CASES)]
        + "\n\n"
        + CASES[(idx + 5) % len(CASES)]
    )
    out = {"text": s, "edits": []}
    for step in range(count):
        choices = [
            "中",
            " ",
            "\n",
            "🏵️",
            "A",
            "**",
            "[",
            "]",
            "*",
            "|",
            "`",
            "> ",
            "# ",
            "- ",
            "\\",
            "](a)",
            "!",
            "\r\n",
            "\t",
            "<",
            "后",
            "。",
            "~",
            "_",
            "$",
            "",
            ":",
            "---",
            "```",
            "[a]: x",
        ]
        at = r.randrange(len(s) + 1)
        end = min(len(s), at + r.choice([0, 0, 0, 0, 1, 2, 4]))
        v = r.choice(choices)
        if at == end and not v:
            v = "字"
        batch = [(at, end, v)]
        if step % 11 == 10 and end + 2 < len(s):
            b = r.randrange(end + 1, len(s))
            batch.append((b, b + 1, r.choice(choices)))
        out["edits"].append(
            [[len(s[:a].encode()), len(s[:b].encode()), new] for a, b, new in batch]
        )
        for a, b, new in reversed(batch):
            s = s[:a] + new + s[b:]
    return out


def nested_tables():
    """Cross container prefixes, table endings and unprefixed continuations."""
    prefixes = [
        ("> ", "> "),
        ("> > ", "> > "),
        ("- ", "  "),
        ("1. ", "   "),
        ("> - ", ">   "),
        ("- > ", "  > "),
    ]
    suffixes = ["n", "|4|3|", " # n", "    indented", "|", "\n", "[x](x)", "*n*"]
    for i, (first, next_line) in enumerate(prefixes):
        rows = [
            "",
            "t",
            "|th|yes|",
            "c\n" + next_line + "t",
            "|",
            "\n" + next_line + "h",
            "# hh",
            "\u00a7" * 3,
            "---",
        ]
        for j, suffix in enumerate(suffixes):
            for k, row in enumerate(rows):
                tail = next_line + row + "\n" if row else ""
                yield (
                    f"table-{i}-{j}-{k}",
                    {"text": f"{first}a|b\n{next_line}-|-\n{tail}{suffix}\n"},
                )


def public(seeds=16, steps=32, quick=False):
    if not quick:
        yield from upstream()
        yield from nested_tables()
    for n, s in enumerate(CASES):
        yield f"fixture-{n}", {"text": s}
    for n, s in enumerate(GUARDS):
        yield f"guard-{n}", {"text": s}
    if not quick:
        files = [
            *ROOT.glob("*.md"),
            *(ROOT / "docs").rglob("*.md"),
            *(ROOT / "crates").rglob("*.md"),
        ]
        # WindowsPath orders names without case. Normalize the sort key as
        # well as the reported name so the two hosts see the same stream.
        for f in sorted(files, key=lambda file: file.relative_to(ROOT).as_posix()):
            yield (
                "repo/" + str(f.relative_to(ROOT)).replace(os.sep, "/"),
                {"text": f.read_bytes().decode()},
            )
    for seed in range(seeds):
        yield f"seed-{seed}", edits(seed, steps)
