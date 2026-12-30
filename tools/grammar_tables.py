"""Lossless block indirection for the locked Tree-sitter dense tables.

Only build-local copies are modified. Parse the closed set of array initializers
and check against the nine tables in Violet 0.1.2 (Linux and Windows x64).
Compatible unpacked languages keep their normal lookup and lookahead paths.
"""

import array
import hashlib
import json
import os
import re
import sys
from pathlib import Path

DIGESTS = {
    "codebook-tree-sitter-latex": "882622ab0f4307b811fe4eb805bf1438248833434fcafd54830d84029431afb8",
    "tree-sitter-bash": "63aa2bab9dbcd5a4b1e88d4f422148ecc9bbbdfb65e98fe113bb538697b8ed56",
    "tree-sitter-c": "5e9988d09a780efba25308f975d929b1934179ca8ea4f6425c85f21a86787f3a",
    "tree-sitter-cpp": "21f3a4a28b7775284c94ac6fb6067b10a89a3726cde0287d0a1e9c76e36d58fa",
    "tree-sitter-json": "8a1625c4245c75c704656999aafd0084318bdd30070c1aa875c22cc413ed6237",
    "tree-sitter-python": "5a8cee0bdd0dd2475a53505db4108318a660754d33f258a81e81f8f59dbe8135",
    "tree-sitter-rust": "c2d2839dc649aa92192fe8da2d083b6bfc4fa0395fd6592180d6205106d3ab29",
    "tree-sitter-toml-ng": "3791e389fcbceff2b0d131aefb7d90dacdc6a1a81eca87b3db66bd9433338ba8",
    "tree-sitter-yaml": "7ea811ea1175f04b7c71ac85ec4ac37845e944bff3375d5e405c066f2e974407",
}
NAMES = () if os.getenv("VIOLET_GRAMMAR_TABLES") == "0" else ("tree-sitter", *DIGESTS)
KEY = Path(__file__).read_bytes() + repr(NAMES).encode()


def replace(source, old, new, n=1):
    if source.count(old) != n:
        raise ValueError(f"Unexpected Tree-sitter input: {old}")
    return source.replace(old, new)


def reader(source):
    # TSStateId is uint16_t. The high bit of the 32-bit count cannot be set
    # on an unmodified grammar. No changes to TSLanguage layout or symbol IDs.
    marker = "static inline uint16_t ts_language_lookup("
    helpers = """static inline uint32_t violet_state_count(const TSLanguage *lang) {
  return lang->large_state_count & 0x7fffffffU;
}
static inline const uint16_t *violet_dense_row(const TSLanguage *lang, TSStateId state) {
  uint32_t stride = lang->symbol_count;
  if (lang->large_state_count & 0x80000000U) stride = (stride + 15) / 16;
  return lang->parse_table + state * stride;
}
static inline uint16_t violet_value(const TSLanguage *lang, const uint16_t *row, TSSymbol symbol) {
  if (!(lang->large_state_count & 0x80000000U)) return row[symbol];
  const uint16_t *blocks = lang->parse_table +
    violet_state_count(lang) * ((lang->symbol_count + 15) / 16);
  return blocks[16 * row[symbol >> 4] + (symbol & 15)];
}

"""
    source = replace(source, "self->large_state_count", "violet_state_count(self)", 4)
    source = replace(source, marker, helpers + marker)
    source = replace(
        source,
        "return self->parse_table[state * self->symbol_count + symbol];",
        "return violet_value(self, violet_dense_row(self, state), symbol);",
    )
    source = replace(
        source,
        "data = &self->parse_table[state * self->symbol_count];",
        "data = violet_dense_row(self, state);",
    )
    source = replace(source, "&& !row[symbol]", "&& !violet_value(self->language, row, symbol)")
    return replace(
        source,
        "self->table_value = row[symbol];",
        "self->table_value = violet_value(self->language, row, symbol);",
    )


def original(source):
    def count(name):
        return int(re.search(rf"^#define {name} (\d+)", source, re.MULTILINE)[1])

    height, width = count("LARGE_STATE_COUNT"), count("SYMBOL_COUNT")
    start = source.index("static const uint16_t ts_parse_table[LARGE_STATE_COUNT][SYMBOL_COUNT] = {")
    end = source.index("\n};", start) + 3
    names = dict(re.findall(r"^  (\w+) = (\d+),", source[:start], re.MULTILINE))
    names["ts_builtin_sym_end"] = "0"
    rows = []
    row_re = re.compile(r"  \[(?:STATE\()?(\d+)\)?\] = \{")
    cell_re = re.compile(r"    \[(\w+)\] = (?:ACTIONS|STATE)\((\d+)\),")
    for line in source[start:end].splitlines()[1:-1]:
        if line == "  },":
            continue
        if cell := cell_re.fullmatch(line):
            rows[-1][int(names[cell[1]])] = int(cell[2])
        elif (row := row_re.fullmatch(line)) and int(row[1]) == len(rows):
            rows.append(array.array("H", [0]) * width)
        else:
            raise ValueError(f"Unknown parse table initializer {line[:100]}")
    if len(rows) != height:
        raise ValueError("Incomplete dense table")
    return start, end, rows


def pack(source, name):
    start, end, rows = original(source)
    raw = b"".join(row.tobytes() for row in rows)
    if sys.byteorder != "little" or hashlib.sha256(raw).hexdigest() != DIGESTS[name]:
        raise ValueError(f"Grammar changed, revalidate before packaging {name}")
    ids = {}
    refs = array.array("H")
    for row in rows:
        for i in range(0, len(row), 16):
            chunk = row[i : i + 16].tobytes().ljust(32, b"\0")
            refs.append(ids.setdefault(chunk, len(ids)))
    chunks = list(ids)
    stride = (len(rows[0]) + 15) // 16
    for i, row in enumerate(rows):
        before = row.tobytes()
        restored = b"".join(chunks[k] for k in refs[i * stride : (i + 1) * stride])
        if restored[: len(before)] != before:
            raise ValueError(f"Reconstruction mismatch {name} state {i}")
    data = array.array("H", refs.tobytes() + b"".join(chunks))
    size = min(len(raw), 2 * len(data))
    report = {
        "bytes": len(raw),
        "packed": size,
        "states": len(rows),
        "symbols": len(rows[0]),
        "sha256": DIGESTS[name],
    }
    if size == len(raw):
        return source, report
    lines = [",".join(map(str, data[i : i + 20])) + "," for i in range(0, len(data), 20)]
    source = (
        source[:start]
        + "static const uint16_t ts_parse_table[] = {\n"
        + "\n".join(lines)
        + "\n};"
        + source[end:]
    )
    source = replace(source, ".parse_table = &ts_parse_table[0][0],", ".parse_table = ts_parse_table,")
    source = replace(
        source,
        ".large_state_count = LARGE_STATE_COUNT,",
        ".large_state_count = 0x80000000U | LARGE_STATE_COUNT,",
    )
    return source, report


def apply(stage):
    if not NAMES:
        return
    header = stage / "tree-sitter/src/language.h"
    header.write_text(reader(header.read_text(encoding="utf-8")), encoding="utf-8", newline="\n")
    report = {}
    for name in DIGESTS:
        path = stage / name / "src/parser.c"
        source, report[name] = pack(path.read_text(encoding="utf-8"), name)
        path.write_text(source, encoding="utf-8", newline="\n")
    (stage / "grammars.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
