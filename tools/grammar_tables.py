"""Lossless dense blocks and sparse symbol pools for the locked Tree-sitter tables.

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
    # TSStateId is uint16_t. The two high bits of the 32-bit count cannot be set
    # on an unmodified grammar. No changes to TSLanguage layout or symbol IDs.
    marker = "static inline uint16_t ts_language_lookup("
    helpers = """static inline uint32_t violet_state_count(const TSLanguage *lang) {
  return lang->large_state_count & 0x3fffffffU;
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
    # Intern repeated symbol lists, without reordering the lookahead stream.
    # The public TSLanguage ABI stays unchanged. Only the private iterator
    # needs a second cursor while it walks a shared list.
    source = replace(source, "  const uint16_t *group_end;\n",
                     "  const uint16_t *group_end;\n  const uint16_t *packed_groups;\n")
    source = replace(source, "    .group_end = group_end,",
                     """    .group_end = group_end,
    .packed_groups = (self->large_state_count & 0x40000000U) ? group_end : NULL,""")
    source = replace(source, "    uint16_t group_count = *(data++);",
                     """    uint16_t group_count = *(data++);
    if (self->large_state_count & 0x40000000U) {
      for (uint32_t i = 0; i < group_count; i++, data += 2) {
        uint16_t key = data[1];
        if (key < 0x8000U) {
          if (key == symbol) return data[0];
        } else {
          const uint16_t *list = self->small_parse_table + (key & 0x7fffU);
          for (uint32_t j = 1; j <= list[0]; j++) {
            if (list[j] == symbol) return data[0];
          }
        }
      }
      return 0;
    }""")
    source = replace(source, """      self->table_value = *(self->data++);
      uint32_t symbol_count = *(self->data++);""",
                     """      uint32_t symbol_count;
      if (self->packed_groups) {
        const uint16_t *entry = self->packed_groups;
        self->packed_groups += 2;
        self->table_value = entry[0];
        if (entry[1] < 0x8000U) {
          self->data = entry + 1;
          symbol_count = 1;
        } else {
          self->data = self->language->small_parse_table + (entry[1] & 0x7fffU);
          symbol_count = *(self->data++);
        }
      } else {
        self->table_value = *(self->data++);
        symbol_count = *(self->data++);
      }""")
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


# Hash the two sparse C initializers together, including state offsets.
SPARSE_DIGESTS = {
    "codebook-tree-sitter-latex": "04fa3ccbb7d3f38028db42e9858f0d5d3af1d4840f8cc1cce3edd77912885c19",
    "tree-sitter-bash": "4e07d9f8ab039422cc179c3a963a3501c777f0f387c4a795eebefd52c82d74c8",
    "tree-sitter-c": "43ab6f55738a2d8d05c6d1ee68a5403c4f792ada309a9af6819b2262f3b929e8",
    "tree-sitter-cpp": "8f638aefb3dc3fc096c426bd28162d8cb148160a41a9617293a362e4fd5bbedf",
    "tree-sitter-json": "69cdb6e67ae3fac496588cf3142f291487628828aa4f0c7c0809f8af1784b1e1",
    "tree-sitter-python": "77b81d29ff6040f3199f0d0ee962a7148ea805e25eb2f9b511c43b834dfaaf38",
    "tree-sitter-rust": "2ccfffcf1088817deffa8cf7a976062918ba2ff147789e466107e335f63ff1da",
    "tree-sitter-toml-ng": "0db7b05a2cd43eacb9f0bea9986c454392a448f47f4120a81b4772f3c10dffbc",
    "tree-sitter-yaml": "66930c9d23e075aa2bb04da299f40dace0e42428d29c6f7431aa7ca0b179d232",
}

SPARSE_TABLE = "static const uint16_t ts_small_parse_table[] = {"
SPARSE_MAP = "static const uint32_t ts_small_parse_table_map[] = {"


def sparse_original(source, name):
    start = source.index(SPARSE_TABLE)
    middle = source.index(SPARSE_MAP, start)
    end = source.index("\n};", middle) + 3
    if hashlib.sha256(source[start:end].encode()).hexdigest() != SPARSE_DIGESTS[name]:
        raise ValueError(f"Revalidate sparse grammar {name}")
    names = {k: int(v) for k, v in re.findall(r"^  (\w+) = (\d+),", source[:start], re.M)}
    names["ts_builtin_sym_end"] = 0
    offsets = array.array("I")
    raw = array.array("H")
    row = re.compile(r"  \[(\d+)\] = (\d+),")
    group = re.compile(r"    (?:ACTIONS|STATE)\((\d+)\), (\d+),")
    for line in source[start:middle].splitlines()[1:]:
        if line.startswith("      "):
            raw.append(names[line[6:-1]])
        elif m := group.fullmatch(line):
            raw.extend((int(m[1]), int(m[2])))
        elif m := row.fullmatch(line):
            if len(raw) != int(m[1]):
                raise ValueError(f"Invalid sparse row {name}")
            offsets.append(len(raw))
            raw.append(int(m[2]))
        elif line not in ("};", ""):
            raise ValueError(f"Unexpected sparse entry {line[:100]}")
    states = int(re.search(r"^#define STATE_COUNT (\d+)", source, re.M)[1])
    first = int(re.search(r"^#define LARGE_STATE_COUNT (\d+)", source, re.M)[1])
    original_map = re.findall(r"\[SMALL_STATE\((\d+)\)\] = (\d+),", source[middle:end])
    if len(offsets) != states - first or original_map != [
        (str(first + i), str(n)) for i, n in enumerate(offsets)
    ]:
        raise ValueError(f"Unexpected sparse state map {name}")
    return start, end, offsets, raw


def initializer(declaration, words):
    lines = [",".join(map(str, words[i : i + 20])) + "," for i in range(0, len(words), 20)]
    return declaration + "\n" + "\n".join(lines) + "\n};"


def pack_sparse(source, name, report):
    """Rows hold pairs of action and symbol. A tagged symbol is an offset
    into shared ordered symbol lists at the beginning of the same array."""
    start, end, offsets, raw = sparse_original(source, name)
    pool = array.array("H")
    entries = array.array("H")
    index = array.array("I")
    shared = {}
    for row, pos in enumerate(offsets):
        count = raw[pos]
        index.append(len(entries))
        entries.append(count)
        pos += 1
        for _ in range(count):
            value, n = raw[pos : pos + 2]
            pos += 2
            if not n or pos + n > len(raw):
                raise ValueError(f"Invalid symbol group in {name}")
            if n == 1:
                key = raw[pos]
                if key >= 0x8000:
                    raise ValueError(f"Symbol too large in {name}")
            else:
                symbols = raw[pos : pos + n]
                block = symbols.tobytes()
                if block not in shared:
                    if len(pool) >= 0x8000:
                        raise ValueError(f"Symbol pool too large in {name}")
                    shared[block] = 0x8000 | len(pool)
                    pool.append(n)
                    pool.extend(symbols)
                key = shared[block]
            entries.extend((value, key))
            pos += n
        if pos != (offsets[row + 1] if row + 1 < len(offsets) else len(raw)):
            raise ValueError(f"Incomplete symbol group in {name}")
    table = pool + entries
    index = array.array("I", (i + len(pool) for i in index))
    before = 2 * len(raw) + 4 * len(offsets)
    after = 2 * len(table) + 4 * len(index)
    report.update(sparse_states=len(index), sparse_bytes=before, sparse_packed=min(before, after))
    if after >= before:
        return source
    data = initializer(SPARSE_TABLE, table) + "\n\n" + initializer(SPARSE_MAP, index)
    return replace(
        source[:start] + data + source[end:],
        ".large_state_count = ",
        ".large_state_count = 0x40000000U | ",
    )


def apply(stage):
    if not NAMES:
        return
    header = stage / "tree-sitter/src/language.h"
    header.write_text(reader(header.read_text(encoding="utf-8")), encoding="utf-8", newline="\n")
    report = {}
    for name in DIGESTS:
        path = stage / name / "src/parser.c"
        source, report[name] = pack(path.read_text(encoding="utf-8"), name)
        source = pack_sparse(source, name, report[name])
        path.write_text(source, encoding="utf-8", newline="\n")
    (stage / "grammars.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
