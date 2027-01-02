"""Exercise all dense and sparse lookups and the real patched C lookahead iterator."""

import array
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
import grammar_tables

PROBE = r"""
#include <stdio.h>
#include "language.h"
int main(void) {
    unsigned rows, width, packed, count;
    if (scanf("%u %u %u %u", &rows, &width, &packed, &count)!=4 || getchar()!='\n') return 1;
    uint16_t *values=calloc(count, sizeof(*values));
    if (!values || fread(values, sizeof(*values), count, stdin)!=count) return 2;
    TSLanguage lang={.parse_table=values, .symbol_count=width,
      .large_state_count=rows|(packed ? 0x80000000U : 0)};
    // token_count=0 exercises all columns as transitions, so the real
    // lookahead iterator returns raw table values without action decoding.
    for (unsigned i=0;i<rows;++i) {
        LookaheadIterator cursor=ts_language_lookaheads(&lang,i);
        for (unsigned j=0;j<width;++j) {
            uint16_t expected;
            if (fread(&expected,2,1,stdin)!=1) return 3;
            if (ts_language_lookup(&lang,i,j)!=expected ||
                ts_language_has_actions(&lang,i,j)!=(expected!=0)) return 4;
            if (expected!=0 && (!ts_lookahead_iterator__next(&cursor)||
                 cursor.symbol!=j||cursor.table_value!=expected)) return 5;
        }
        if (ts_lookahead_iterator__next(&cursor) || ts_lookahead_iterator__next(&cursor)) return 6;
    }
    // The original sparse table remains the reference for hits, misses,
    // exact group ordering and the final end-of-iteration sentinel.
    unsigned sparse, n_old, n_new, shared;
    if (scanf("%u %u %u %u", &sparse, &n_old, &n_new, &shared)!=4 || getchar()!='\n') return 7;
    uint16_t *old=calloc(n_old,2), *next=calloc(n_new,2);
    uint32_t *map=calloc(sparse,4), *index=calloc(sparse,4);
    if (!old || !next || !map || !index ||
        fread(old,2,n_old,stdin)!=n_old || fread(next,2,n_new,stdin)!=n_new ||
        fread(map,4,sparse,stdin)!=sparse || fread(index,4,sparse,stdin)!=sparse) return 8;
    TSLanguage ref = {.symbol_count=width, .large_state_count=rows,
                      .small_parse_table=old, .small_parse_table_map=map};
    lang.small_parse_table=next;
    lang.small_parse_table_map=index;
    if (shared) lang.large_state_count |= 0x40000000U;
    for (unsigned i=rows;i<rows+sparse;i++) {
        LookaheadIterator a=ts_language_lookaheads(&ref,i), b=ts_language_lookaheads(&lang,i);
        while (ts_lookahead_iterator__next(&a)) {
            if (!ts_lookahead_iterator__next(&b) || a.symbol!=b.symbol ||
                a.table_value!=b.table_value || a.next_state!=b.next_state) return 9;
        }
        if (ts_lookahead_iterator__next(&b) || ts_lookahead_iterator__next(&b)) return 10;
        for (unsigned j=0;j<width;j++) {
            if (ts_language_lookup(&lang,i,j)!=ts_language_lookup(&ref,i,j)) return 11;
        }
    }
    free(old); free(next); free(map); free(index);
    free(values);
    return 0;
}
"""


def palette_boundaries(runner):
    # The second and fourth columns are identical in the first two rows
    # but different in the third. No row prefix is proof of equivalence.
    cases = [
        [[0] * 17, [65535] * 17],
        [[51, 20, 51, 20, 0], [11, 12, 11, 12, 0], [7, 8, 7, 9, 9]],
        [list(range(256)), [0] + list(range(65535, 65280, -1))],
        [[(i + j) % 13 for j in range(527)] for i in range(37)],
    ]
    for matrix in cases:
        rows = [array.array("H", r) for r in matrix]
        values, _, _, _ = grammar_tables.dense_palette(rows)
        head = f"{len(rows)} {len(rows[0])} 1 {len(values)}\n".encode()
        # One empty sparse state with two u16 counts and two u32 offsets.
        tail = b"1 1 1 0\n" + bytes(12)
        raw = b"".join(r.tobytes() for r in rows)
        subprocess.run([runner], input=head + values.tobytes() + raw + tail, check=True)
    try:
        grammar_tables.dense_palette([array.array("H", range(1, 257))])
    except ValueError as error:
        if "255 actions" not in str(error):
            raise
    else:
        raise ValueError("A selector wider than eight bits was silently truncated")


def main():
    root = gpui.prepare().parent
    tree = root / "tree-sitter"
    report = json.loads((root / "grammars.json").read_text())
    registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    lock = tomllib.loads(Path("Cargo.lock").read_text())["package"]
    with tempfile.TemporaryDirectory() as td:
        runner = Path(td) / "probe"
        subprocess.run(
            [
                "cc",
                "-std=c11",
                "-O2",
                "-D_DEFAULT_SOURCE",
                "-I",
                tree / "src",
                "-I",
                tree / "include",
                "-x",
                "c",
                "-",
                "-o",
                runner,
            ],
            input=PROBE.encode(),
            check=True,
        )
        palette_boundaries(runner)
        for name, data in report.items():
            (pkg,) = (p for p in lock if p["name"] == name)
            folder = name + "-" + pkg["version"]
            path = next(
                p
                for p in registry.glob("*/" + folder + ".crate")
                if hashlib.sha256(p.read_bytes()).hexdigest() == pkg["checksum"]
            )
            with tarfile.open(path) as archive:
                src = archive.extractfile(folder + "/src/parser.c").read().decode()
            _, _, rows = grammar_tables.original(src)
            raw = b"".join(r.tobytes() for r in rows)
            if hashlib.sha256(raw).hexdigest() != data["sha256"]:
                raise ValueError("Unexpected source data for " + name)
            packed = data["bytes"] != data["packed"]
            values = raw
            code = (root / name / "src/parser.c").read_text()
            if packed:
                table = code.split("static const uint16_t ts_parse_table[] = {", 1)[1].split("};", 1)[0]
                values = array.array("H", map(int, re.findall(r"\d+", table))).tobytes()
            if len(values) != data["packed"]:
                raise ValueError("Invalid packed size")
            header = f"{data['states']} {data['symbols']} {int(packed)} {len(values) // 2}\n"
            _, _, offsets, old = grammar_tables.sparse_original(src, name)
            shared = data["sparse_bytes"] != data["sparse_packed"]
            new, indices = old, offsets
            if shared:
                def numbers(declaration, kind):
                    body = code.split(declaration, 1)[1].split("};", 1)[0]
                    return array.array(kind, map(int, re.findall(r"\d+", body)))

                new = numbers(grammar_tables.SPARSE_TABLE, "H")
                indices = numbers(grammar_tables.SPARSE_MAP, "I")
            if len(indices) != len(offsets) or 2 * len(new) + 4 * len(indices) != data["sparse_packed"]:
                raise ValueError("Invalid sparse size")
            sparse = f"{len(offsets)} {len(old)} {len(new)} {int(shared)}\n".encode()
            parts = [a.tobytes() for a in (old, new, offsets, indices)]
            subprocess.run([runner], input=header.encode() + values + raw + sparse + b"".join(parts), check=True)
    print(
        json.dumps(
            {
                "grammars": len(report),
                "sparse_states": sum(d["sparse_states"] for d in report.values()),
                "sparse_cells": sum(d["sparse_states"] * d["symbols"] for d in report.values()),
                "sparse_input_bytes": sum(d["sparse_bytes"] for d in report.values()),
                "sparse_packed_bytes": sum(d["sparse_packed"] for d in report.values()),
                "states": sum(d["states"] for d in report.values()),
                "cells": sum(d["bytes"] // 2 for d in report.values()),
                "input_bytes": sum(d["bytes"] for d in report.values()),
                "packed_bytes": sum(d["packed"] for d in report.values()),
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
