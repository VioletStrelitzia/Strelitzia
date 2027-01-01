"""Short native text and worksheet profiles. Only synthetic inputs."""

import json
import statistics

from .build import ROOT, digest, save_report, source_id
from .markdown import RESULTS, ensure_budget
from .md_large import optimized
from .md_metrics import pin_cpu

EXPECTED = (
    {
        (key, unit)
        for key in (
            "multiline",
            "continuous",
            "plain_lines",
            "quote",
            "definitions",
            "references",
            "footnotes",
        )
        for unit in ("events", "document")
    }
    | {("escaped", "events"), ("xlsx", "date_columns")}
    | {
        (key, unit)
        for key in ("ascii", "cjk", "cluster")
        for unit in ("motion", "layout_breaks")
    }
)
SHEET = "8979552402b267392745e2db2d68757c0110423e718d61730a5aed04837354b2"


def decode(kernel, sheet):
    observations = [json.loads(line) for line in kernel.splitlines()]
    ownership = observations.pop()
    checksum, worksheet = [json.loads(line) for line in sheet.splitlines()]
    if ownership != {"owned_in_multiline": 0} or checksum != {"sheet_blake3": SHEET}:
        raise ValueError("Unexpected ownership or worksheet text")
    observations.append(worksheet)
    if (
        len(observations) != len(EXPECTED)
        or {(row["name"], row["unit"]) for row in observations} != EXPECTED
    ):
        raise ValueError("Missing or duplicate observations")
    for row in observations:
        if (
            len(row["time_ns"]) != 4
            or len(row["check"]) != 3
            or row["bytes"] < 1
            or any(
                type(n) is not int or n < 0
                for n in [
                    *row["time_ns"],
                    *row["check"],
                    row["peak"],
                    row["allocations"],
                ]
            )
        ):
            raise ValueError("Malformed text kernel result")
        if row["unit"] in ("motion", "layout_breaks") and (
            row["peak"] or row["allocations"]
        ):
            raise ValueError("Unexpected cursor heap traffic")
        if (
            row["name"] in ("plain_lines", "continuous")
            and row["unit"] == "events"
            and row["peak"] > 2 * row["bytes"]
        ):
            raise ValueError("Long paragraph held more than twice its input")
    return observations


def measure(run, cpu=None, extended=False):
    prefix = pin_cpu(cpu)
    stamp = source_id()
    binary = optimized(run, directory=RESULTS / "text")
    image = digest(binary)

    def launch(flag):
        return run.run("text kernel " + flag, *prefix, binary, flag, capture=True)

    first = decode(launch("--kernel"), launch("--sheet"))
    second = decode(launch("--kernel"), launch("--sheet"))
    for a, b in zip(first, second, strict=True):
        if any(
            a[key] != b[key]
            for key in ("name", "unit", "bytes", "check", "allocations", "peak")
        ):
            raise ValueError("Repeated workload changed: " + a["name"])
        a["time_ns"].extend(b["time_ns"])
        print(
            a["name"],
            a["unit"],
            "median ms",
            round(statistics.median(a["time_ns"]) / 1e6, 4),
            "allocations",
            a["allocations"],
            "peak",
            a["peak"],
        )
    if digest(binary) != image or stamp != source_id():
        raise ValueError("Inputs changed during measurement")
    result = {
        "program": image,
        "source": stamp,
        "cpu": cpu,
        "rows": first,
        "sheet_blake3": SHEET,
    }
    if extended:
        from .text_cases import fingerprints

        program = optimized(run, "md_probe", directory=RESULTS / "text")
        hashes = fingerprints(program, run.remaining)
        expected = json.loads(
            (ROOT / "benchmarks/fixtures/markdown-long.json").read_bytes()
        )
        if hashes != expected:
            raise ValueError(
                "Long-document semantics changed. Inspect " + str(hashes["groups"])
            )
        result["long"] = hashes
        print("Long Markdown", hashes["cases"], "cases", hashes["edits"], "edits")
    ensure_budget()
    save_report(RESULTS / "text/results.json", result)
