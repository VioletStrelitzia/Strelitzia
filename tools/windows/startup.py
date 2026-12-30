"""Run the 0.2.0 startup probe or summarize its CSV without activating Violet."""

import argparse
import csv
import hashlib
import io
import json
import math
import os
import statistics
import subprocess
import sys
import tempfile
from itertools import pairwise
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TASKS = ("empty", "markdown", "10MiB")
STAGES = (600, 5000, 30000)
COLUMNS = [
    "runtime",
    "task",
    "round",
    "window_us",
    "paint_us",
    "ready_us",
    "window_visible_us",
    "dpi",
    "stage_ms",
    "sampled_us",
    "working_set_bytes",
    "private_bytes",
    "peak_working_set_bytes",
    "page_faults",
]
TIMING = COLUMNS[3:7]
LIMIT = 1 << 20


def decode(raw):
    if len(raw) > LIMIT:
        raise ValueError("Expected a probe CSV smaller than 1 MiB")
    encoding = "utf-16" if raw.startswith((b"\xff\xfe", b"\xfe\xff")) else "utf-8-sig"
    lines = csv.reader(io.StringIO(raw.decode(encoding), newline=""), strict=True)
    if next(lines, []) != COLUMNS:
        raise ValueError("Unexpected probe CSV header")
    samples = []
    for row in lines:
        if not row:
            continue
        if (
            len(row) != len(COLUMNS)
            or row[0] not in ("windows", "wine")
            or row[1] not in TASKS
            or any(not x.isascii() or not x.isdecimal() or len(x) > 20 for x in row[2:])
        ):
            raise ValueError(f"Invalid probe record #{len(samples) + 1}")
        sample = dict(zip(COLUMNS, row[:2] + list(map(int, row[2:])), strict=True))
        if (
            sample["round"] > 50
            or sample["stage_ms"] not in STAGES
            or not all(sample[k] for k in (*TIMING, "dpi", "working_set_bytes"))
            or sample["window_us"] > sample["paint_us"]
            or sample["paint_us"] > sample["ready_us"]
            or sample["sampled_us"]
            < max(sample["ready_us"], sample["window_visible_us"])
            or (sample["task"] == "empty" and sample["paint_us"] != sample["ready_us"])
        ):
            raise ValueError(
                f"Inconsistent probe markers at record #{len(samples) + 1}"
            )
        samples.append(sample)
        if len(samples) > len(TASKS) * (1 + 50 * len(STAGES)):
            raise ValueError("Too many probe records")
    return samples


def quantiles(values, divisor):
    values = sorted(values)
    n = len(values)

    def scale(value):
        return round(value / divisor, 4)

    return {
        "n": n,
        "median": scale(statistics.median(values)),
        "p95": scale(values[math.ceil(0.95 * n) - 1]),
        "p99": scale(values[math.ceil(0.99 * n) - 1]),
        "max": scale(values[-1]),
    }


def summarize(samples, rounds, staged):
    """Require an explicit expected length so a truncated run cannot look complete."""
    if not 1 <= rounds <= 50 or len({s["runtime"] for s in samples}) != 1:
        raise ValueError("Expected 1 to 50 rounds under a single runtime")
    stages = STAGES if staged else STAGES[:1]
    expected = [
        (r, task, ms)
        for r in range(rounds + 1)
        for task in TASKS
        for ms in (stages if r else STAGES[:1])
    ]
    if [(s["round"], s["task"], s["stage_ms"]) for s in samples] != expected:
        raise ValueError("Incomplete, duplicated or out-of-order probe run")
    for previous, sample in pairwise(samples):
        if sample["stage_ms"] == 600:
            continue
        if (
            any(previous[k] != sample[k] for k in TIMING)
            or previous["sampled_us"] >= sample["sampled_us"]
        ):
            raise ValueError("Startup markers changed or stage time failed to increase")

    by_task = {}
    for task in TASKS:
        runs = [s for s in samples if s["task"] == task and s["round"] > 0]
        # A multi-stage launch contributes just one set of start timestamps.
        starts = [s for s in runs if s["stage_ms"] == 600]
        times = {
            key.removesuffix("_us"): quantiles([s[key] for s in starts], 1000)
            for key in TIMING
        }
        memory = {}
        for stage in stages:
            group = [s for s in runs if s["stage_ms"] == stage]
            memory[str(stage)] = {
                "observed_after_ready_ms": quantiles(
                    [s["sampled_us"] - s["ready_us"] for s in group], 1000
                ),
                **{
                    k.removesuffix("_bytes") + "_mib": quantiles(
                        [s[k] for s in group], 1 << 20
                    )
                    for k in (
                        "working_set_bytes",
                        "private_bytes",
                        "peak_working_set_bytes",
                    )
                    if all(s[k] for s in group)
                },
            }
        by_task[task] = {
            "time_ms": times,
            "memory_after_ready": memory,
            "paint_at_most_60ms": sum(s["paint_us"] <= 60000 for s in starts),
            "editable_at_most_70ms": (
                sum(s["ready_us"] <= 70000 for s in starts) if task != "empty" else None
            ),
        }
    return {
        "runtime": samples[0]["runtime"],
        "rounds": rounds,
        "stage_ms": stages,
        "dpi": sorted({s["dpi"] for s in samples}),
        "method": (
            "Round zero retained only in samples. Median and nearest-rank percentiles. "
            "Window visibility is a window flag. Empty ready is the first directory paint. "
            "Memory in MiB uses process counters, not PSS. Missing or zero private/peak "
            "counters are omitted from summaries. No forced cache eviction."
        ),
        "tasks": by_task,
        "samples": samples,
    }


def fingerprint(file):
    with file.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    return {"bytes": file.stat().st_size, "sha256": digest}


def check_inputs(program, probe):
    reference = ROOT / "docs/measurements/2026-12-29-windows-x64-0.2.0.json"
    release = json.loads(reference.read_bytes())
    image, observer = fingerprint(program), fingerprint(probe)
    matches = [k for k, v in release["editions"].items() if v["exe"] == image]
    if len(matches) != 1 or observer != release["probe"]:
        raise ValueError("Expected the tested 0.2.0 Windows executable and probe")
    return {"edition": matches[0], "program": image, "probe": observer}


def launch(args):
    if sys.platform != "win32" or args.probe is None:
        raise ValueError("Use --run with --probe on Windows")
    app = args.run.resolve(strict=True)
    probe = args.probe.resolve(strict=True)
    identity = check_inputs(app, probe)
    command = [str(probe), str(app), str(args.rounds)]
    if args.stages:
        command.append("--stages")
    env = {k: v for k, v in os.environ.items() if not k.upper().startswith("VIOLET_")}
    version = sys.getwindowsversion()
    with tempfile.TemporaryDirectory(prefix="violet-probe-") as work:
        result = subprocess.run(
            command,
            cwd=work,
            env=env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            check=True,
        )
    if check_inputs(app, probe) != identity:
        raise ValueError("Program or probe changed during measurement")
    identity["system"] = [version.major, version.minor, version.build]
    return result.stdout, identity


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument(
        "--run", type=Path, help="Run this extracted Violet.exe on Windows"
    )
    action.add_argument(
        "--csv", type=Path, help="Parse an existing CSV without running any program"
    )
    parser.add_argument("--probe", type=Path)
    parser.add_argument(
        "--rounds", type=int, required=True, help="Expected rounds after warmup, 1..50"
    )
    parser.add_argument(
        "--stages",
        action="store_true",
        help="Require 600, 5000, 30000 ms per measured launch",
    )
    parser.add_argument("--out", type=Path, required=True, help="New JSON file")
    args = parser.parse_args()
    if not 1 <= args.rounds <= 50:
        parser.error("Expected 1 to 50 rounds")
    if args.out.exists() or args.out.is_symlink() or not args.out.parent.is_dir():
        parser.error("Choose a new file under an existing directory")
    if args.csv is not None:
        if args.probe:
            parser.error("Do not pass --probe when importing CSV")
        with args.csv.open("rb") as stream:
            raw, identity = stream.read(LIMIT + 1), None
    else:
        raw, identity = launch(args)
    report = summarize(decode(raw), args.rounds, args.stages)
    # CSV alone cannot attest the program identity or process exit status.
    report["launched"] = identity
    report["csv_sha256"] = hashlib.sha256(raw).hexdigest()
    with args.out.open("x", encoding="utf-8") as out:
        json.dump(report, out, indent=2)
        out.write("\n")
    print(report["runtime"], args.rounds, "measured rounds per task")


if __name__ == "__main__":
    main()
