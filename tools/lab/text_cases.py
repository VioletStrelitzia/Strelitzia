"""Deterministic long Markdown cases. Freeze by family, never by user input."""

import hashlib
import random

from .markdown import Driver, signature


def cases():
    lines = [
        "纯文字保留连续的投影行。",
        "缩进的 **加粗** 文本 + 一段 *强调* 和 $P(x,y)$ [直链](a)",
        "行尾有两个空格。  ",
        "词尾的硬换行\\",
        "  words **title** [LINK][A] 和 [[笔记#节|😄]]",
        "  甲 [^K]（图） [链接](<图片题目>)",
        " [a]: abc 'title'",
        "正文有两个标记：&amp; _A_ `B` 以及 \\*x\\*。",
        "正文 [前段",
        "继续讲结构整理](a)",
        "分段 `开始",
        "结尾`，有下划线 ______",
        "甲 $a_{b",
        "c}$ 与 **汉字",
        "标点？**接续。",
        "***word***且 [[a|b]]、![](img)",
        "",
        '[Ref]:\n <a>\n "Title"',
        "",
        "```",
        "  abc def ~~s~~ ~A~",
        "```",
        "+++",
        "   ",
        "\tAD",
    ]
    for n in (15, 16, 17, 31, 32, 33, 64, 127):
        for j in range(4):
            for h, pre in enumerate(("", "> ", "> > ", "- ", "    ")):
                for k, nl in enumerate(("\n", "\r\n", "\r")):
                    body = nl.join(pre + lines[j] for _ in range(n))
                    yield (
                        f"lines-{n}-{j}-{h}-{k}",
                        {"text": body + nl + "---" + nl + "## Tail" + nl},
                    )
    for n in range(256):
        r = random.Random(2027 + n)
        nl = r.choice(("\n", "\n", "\r\n"))
        pre = r.choice(("", "> ", " > ", "- ", "  "))
        body = nl.join(
            pre + r.choice(lines[:16] if n < 100 else lines)
            for _ in range(r.randrange(19, 74))
        )
        body += "\n\n[A]: value\n\n[^k]: Here.\n"
        choices = [i for i, b in enumerate(body.encode()) if b & 0xC0 != 0x80]
        at = r.choice(choices)
        token = r.choice(["\n", "🧑🏽‍🚀", "**", "]", " `", "($", "\r\n"])
        yield (
            f"mix-{n}",
            {
                "text": body,
                "edits": [[[at, at, token]], [[at, at + len(token.encode()), ""]]],
            },
        )
    for n in range(96):
        r = random.Random(n)
        body = (
            "|头|值|\n|---|:---:|\n|"
            + "".join(
                r.choices(
                    [
                        "甲",
                        r"\|",
                        r"\\|",
                        r"`x\|`",
                        "**abc**",
                        "[x](p)",
                        "❤️",
                        " $a$ ",
                        "  ",
                        " ß ",
                    ],
                    k=100,
                )
            )
            + "|x|\n"
        )
        yield f"grid-{n}", {"text": body}
    defs = (
        "[a]: x",
        "[a]: <x>",
        "[a]: <x> 'ok'",
        "[a]: \n <a>",
        "[a]: a (b",
        "[a]: <x> ''",
        "[a]: \\(abc\\)",
        '[A]: </x/行> "标题"',
        "[a\\]]: <<x>>",
        "[a]: (空格",
        '[a]: d "',
        "[A]: a()",
        "[^i]: d",
        "[多个\\\n合法]:\n 链接",
    )
    for i, item in enumerate(defs):
        for j, tail in enumerate(
            (
                "",
                ' "title"',
                "  (multi\n line)",
                "[A]: second",
                " - item",
                " <link>",
                '"the" end',
                "    'indented'",
                "inside)",
                '"',
                " \t'caption'\n---",
                " [more]: next",
            )
        ):
            yield (
                f"ref-{i}-{j}",
                {
                    "text": item
                    + "\n"
                    + tail
                    + "\n\n[a] [A][] *[x][a]* [^I] [多个 合法]\n"
                },
            )


def fingerprints(program, remaining):
    """The oracle includes input, edited states, navigation and both projections."""
    digests = {}
    count = edits = 0
    with Driver(program) as driver:
        for name, data in cases():
            remaining()
            family = name.split("-", 1)[0]
            if family not in digests:
                digests[family] = hashlib.sha256()
            rows = driver.request(data)
            steps = len(data.get("edits", []))
            if len(rows) != steps + 1 or any(
                row["syntax"] != row["rope"] or row["full"] != row["incremental"]
                for row in rows
            ):
                raise ValueError("Projection or incremental mismatch in " + name)
            digests[family].update(bytes.fromhex(signature(data, rows)))
            count += 1
            edits += steps
    return {
        "cases": count,
        "edits": edits,
        "groups": {k: v.hexdigest() for k, v in digests.items()},
    }
