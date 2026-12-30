"""Validate paired, isolated mixed-tab pressure runs without discarding slow switches."""

import argparse
import hashlib
import json
from math import ceil, isfinite
from pathlib import Path
from statistics import median


def distribution(values):
    samples = sorted(values)
    if not samples or not all(isfinite(value) and value > 0 for value in samples):
        raise ValueError("Missing or invalid switch samples")
    return {
        "n": len(samples),
        "median": median(samples),
        "p95": samples[ceil(len(samples) * 0.95) - 1],
        "p99": samples[ceil(len(samples) * 0.99) - 1],
        "max": samples[-1],
    }


def summarize(records, image):
    groups = {"32": [], "128": []}
    order = []
    configurations = set()
    for record in records:
        if record["sha256"] != image or len(record["runs"]) != 1:
            raise ValueError("Use single-session records from the same executable")
        run = record["runs"][0]
        if (
            not run.get("passed")
            or run.get("panic")
            or run["tabs"] != 100
            or run.get("verified_files") != 100
            or not run["cycles"]
            or run["restored"] != run["cycles"] + 2
            or run["edits"] != run["cycles"] * 2
            or run["edit_seconds"] < record["seconds"]
        ):
            raise ValueError("Incomplete mixed-tab edit or file verification")
        data = run["pressure"]
        budget = data["budget_mib"]
        if (
            budget not in (32, 128)
            or data["multiplier"] != 3
            or not data.get("undo_verified")
        ):
            raise ValueError("Invalid budget or missing dirty-document restoration")
        switches = data["samples"]
        if len(switches) != 100 or not all(
            t["callbacks"] > 0 and 0 < t["first_us"] <= t["last_observed_us"]
            for t in switches
        ):
            raise ValueError("Expected 100 complete switch samples")
        samples = {
            row["label"]: row for row in run["samples"] if row["label"] != "mixed"
        }
        for label in ("opened", "visited", "revisited", "end", "closed"):
            if label not in samples or samples[label]["ledger"]["loaded"] != (
                0 if label == "closed" else 100
            ):
                raise ValueError("Missing or incomplete memory snapshot")
        if any(samples["closed"]["ledger"].values()):
            raise ValueError("Outstanding document resources after close")
        revisited = samples["revisited"]
        configurations.add(
            (
                record["seconds"],
                record["platform"],
                run["adapter"],
                revisited["ledger"]["text"],
            )
        )
        groups[str(budget)].append((switches, revisited))
        order.append(budget)
    if len(configurations) != 1:
        raise ValueError("Mixed fixtures, adapters or test settings")
    if order not in ([32, 128, 128, 32], [128, 32, 32, 128]):
        raise ValueError("Compare both budgets twice in opposite order")

    result = {}
    for key, cases in groups.items():
        all_switches = [t for batch, _ in cases for t in batch]
        result[key] = {
            "first_ms": distribution([t["first_us"] / 1000 for t in all_switches]),
            "last_observed_ms": distribution(
                [t["last_observed_us"] / 1000 for t in all_switches]
            ),
            "multiple_callbacks": sum(t["callbacks"] > 1 for t in all_switches),
            "revisited_pss_mib": [r["pss"] / 1024 for _, r in cases],
            "revisited_swap_mib": [r["swap"] / 1024 for _, r in cases],
            "derived_mib": [r["ledger"]["derived"] / 2**20 for _, r in cases],
            "evictions": [r["evictions"] for _, r in cases],
        }
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--program", type=Path, default=Path("dist/violet"))
    p.add_argument("--out", type=Path, required=True)
    p.add_argument(
        "reports", type=Path, nargs=4, help="Four report.json files in launch order"
    )
    args = p.parse_args()
    if len({file.resolve() for file in args.reports}) != 4:
        p.error("Expected four distinct files")
    with args.program.open("rb") as stream:
        image = hashlib.file_digest(stream, "sha256").hexdigest()
    records = [json.loads(path.read_bytes()) for path in args.reports]
    summary = summarize(records, image)
    payload = {
        "sha256": image,
        "scope": "Separate diagnostic. Each budget includes 200 timed revisits. Elapsed time is from Tab press to first document viewport or last observed viewport within the sampling window. Neither denotes parser completion. Memory and eviction counts are after the revisit sweep.",
        "summary": summary,
        "records": records,
    }
    text = json.dumps(
        payload, ensure_ascii=False, allow_nan=False, separators=(",", ":")
    )
    with args.out.open("x", encoding="utf-8") as output:
        output.write(text + "\n")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
