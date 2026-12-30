"""Exercise all dense lookups and the real patched C lookahead iterator."""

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
            if (ts_language_lookup(&lang,i,j)!=expected) return 4;
            if (expected!=0 && (!ts_lookahead_iterator__next(&cursor)||
                 cursor.symbol!=j||cursor.table_value!=expected)) return 5;
        }
        if (ts_lookahead_iterator__next(&cursor)) return 6;
    }
    free(values);
    return 0;
}
"""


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
            if packed:
                code = (root / name / "src/parser.c").read_text()
                table = code.split("static const uint16_t ts_parse_table[] = {", 1)[1].split("};", 1)[0]
                values = array.array("H", map(int, re.findall(r"\d+", table))).tobytes()
            if len(values) != data["packed"]:
                raise ValueError("Invalid packed size")
            header = f"{data['states']} {data['symbols']} {int(packed)} {len(values) // 2}\n"
            subprocess.run([runner], input=header.encode() + values + raw, check=True)
    print(
        json.dumps(
            {
                "grammars": len(report),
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
