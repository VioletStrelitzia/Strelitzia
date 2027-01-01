"""Pick bounded, reproducible edits in an already isolated UTF-8 sample."""

import re
from collections import defaultdict

# Select the edit boundary from the actual line. Patterns need not guess
# whether Markdown recognizes a construct. The independent parsers decide.
BOUNDARIES = {
    "fence": (r"^[ \t]*(?:`{3,}|~{3,})[^\r\n]*\r?\n[^\r\n]+\r?\n", "# a\n"),
    "quote": (r"^[ \t]*>(?:[ \t]*>)*[ \t]+[^>\r\n]{3,}\r?\n[ \t]*>", " 中\n>"),
    "list": (r"^[ \t]*[-+*] [^\r\n]+\r?\n[ \t]+[-+*] ", "中\n -"),
    "table": (r"^[ \t]*\|[^|\r\n]+\|[^\r\n]*\r?\n[ \t]*\|[^|\n\r: -]+", "甲\\|乙"),
    "formula": (r"\$\$[^\r\n$]*\r?\n[^$\r\n]+\r?\n", "x+y\n"),
    "wiki": (r"\[\[[^]\r\n]+\]\]", "|页#图"),
    "strong": (r"\*\*[^*\r\n]+[？。！，：]\*\*[\u4e00-\u9fff]", "中**。"),
    "continuation": (r"^[^#>`\n\r\t |*][^\r\n]{6,}\r?\n[^#>`\n\r\t |*][^\r\n]{6,}", "**中\n"),
    "crlf": (r"\r\n[^\r\n]{8,}", ("名", "\r\n", ">", " ")),
    "tex": (r"\\\[[ \t]*\r?\n[^\r\n]+", "p_2\n"),
    "task": (r"^[\t ]*[-+*] \[[ xX]\] ", "核对\n-"),
    "heading": (r"^#{1,6} [^\n\r]{2,}", " [[章"),
}


# Remove an existing delimiter as well as typing new ones. Only the matched
# syntax bytes are reversed. Never split an original CRLF into two edits.
ERASE = {
    "quote": r"^> \|.*\|\r?\n(>) ",
    "fence": r"^[ \t]*(`)``[ \t]*\r?$",
    "display": r"^[ \t]*(\$)\$[ \t]*\r?$",
    "strong": r"(\*)\*[\u4e00-\u9fff]",
    "list": r"^[ \t]*([-*+]) [^\n]+\r?\n[ \t]+[-*+]",
    "join": r"^[^\r\n]{6,}(\r?\n)[^\r\n]{8,}",
    "heading": r"^(#)#+ ",
    "alignment": r"^[ \t]*\|:?(---+)",
    "wiki": r"\[\[[^\]\n]+\](\])",
    "task": r"^[-*] \[([ xX])\] ",
    "code": r"`[^`\r\n]+(`)",
    "tex": r"\\(\])",
}


def remove(text, span):
    start, end = span
    at = len(text[:start].encode())
    value = text[start:end]
    return {"text": text, "edits": [[[at, at + len(value.encode()), ""]], [[at, at, value]]]}


def choose(text):
    for name, (pattern, keys) in BOUNDARIES.items():
        matches = list(re.finditer(pattern, text, re.MULTILINE))
        if not matches:
            continue
        match = matches[len(matches) // 2]
        pos = match.end()
        if name in ("fence", "formula", "continuation", "tex"):
            pos = match.start() + match[0].index("\n") + 1
        elif name == "wiki":
            pos -= 2
        elif name == "strong":
            pos -= 3
        yield name, pos, len(matches), keys


def sequence(text, position, keys):
    pos = len(text[:position].encode())
    edits = []
    undo = []
    for value in keys:
        end = pos + len(value.encode())
        edits.append([[pos, pos, value]])
        undo.append([[pos, end, ""]])
        pos = end
    return {"text": text, "edits": edits + undo[::-1]}


def stress(source, coverage):
    # Bound both input bytes and the number of full projections in the lab.
    candidates = defaultdict(list)
    copies = {}
    erase = defaultdict(list)
    for i, raw, text in source.copies():
        at = len(text) // 2
        if text[at - 1 : at + 1] == "\r\n":
            at += 1
        yield i, sequence(text, at, ("甲",))
        if len(raw) > 128 << 10:
            continue
        copies[i] = text
        for kind, pattern in ERASE.items():
            matches = list(re.finditer(pattern, text, re.MULTILINE))
            if matches:
                erase[kind].append((len(matches), i, matches[len(matches) // 2].span(1)))
        for name, pos, score, keys in choose(text):
            candidates[name].append((score, i, pos, keys, len(raw)))
    for name, rows in candidates.items():
        used = set()
        for lo, hi in [(8000, 55000), (1500, 8000)]:
            options = [r for r in rows if lo <= r[-1] < hi and r[1] not in used]
            if not options and not used:
                options = rows
            if options:
                _, i, pos, keys, _ = max(options)
                used.add(i)
                coverage[name] = coverage.get(name, 0) + 1
                yield name, sequence(copies[i], pos, keys)
    for kind, options in erase.items():
        name = "delete_" + kind
        for _, i, span in sorted(options, reverse=True)[:2]:
            coverage[name] = coverage.get(name, 0) + 1
            yield name, remove(copies[i], span)
