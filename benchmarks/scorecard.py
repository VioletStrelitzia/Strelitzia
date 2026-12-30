"""Combine completed synthetic Weston workloads without dropping slow samples."""

import argparse
import json
from collections import defaultdict
from hashlib import sha256
from math import ceil, isfinite
from pathlib import Path
from statistics import median

FILES = [
    "results.json",
    "continuous.json",
    "trace-view.json",
    "md-tabs.json",
    "viewport.json",
    "data-view.json",
]


def image(path):
    return {
        "bytes": path.stat().st_size,
        "sha256": sha256(path.read_bytes()).hexdigest(),
    }


def stats(values, goal):
    ordered = sorted(values)
    n = len(ordered)
    if not n or any(not isfinite(v) for v in ordered):
        raise ValueError("Expected finite measurements")
    result = {
        "n": n,
        "median": median(ordered),
        "p95": ordered[ceil(0.95 * n) - 1],
        "p99": ordered[ceil(0.99 * n) - 1],
        "max": ordered[-1],
    }
    if goal is not None:
        result["goal"] = goal
        passed = sum(v <= goal for v in ordered)
        result.update(at_most_goal=passed, percent=round(100 * passed / n, 2))
    return {k: round(v, 5) if isinstance(v, float) else v for k, v in result.items()}


def disk_runs(paths, images):
    for path in paths:
        p = path.resolve()
        binary = json.loads((p / "images.json").read_bytes())
        for k, v in binary.items():
            if v != images.get(k):
                raise ValueError(f"Wrong image in {p.name} for {k}")
        (filename,) = [f for f in FILES if (p / f).is_file()]
        rows = json.loads((p / filename).read_bytes())
        rows = rows["samples"] if isinstance(rows, dict) else rows
        yield p.name, filename, list(binary), rows


def combine(paths, images):
    return summarize(disk_runs(paths, images), images)


def verify_samples(report):
    """Recompute the published series directly from compact, path-free samples."""
    runs = ((r["source"], r["work"], r["images"], r["samples"]) for r in report["runs"])
    observed = summarize(runs, report["images"])
    if observed["gpu"] != report["gpu"] or observed["summary"] != report["summary"]:
        raise ValueError("Stored statistics do not match raw observations")


def tab_splits(row):
    """Cross-check relative timings against the corresponding observed key."""
    columns = [
        "send_to_client",
        "dispatch_and_frame_before_viewport",
        "viewport",
        "trace_to_receiver",
    ]
    hold = row.get("tab_hold_ms", 0)
    if not 0 <= hold <= 100 or len(row["tab_stages"]) != row["count"]:
        raise ValueError("Incomplete tab diagnostic")
    for visit, sample in zip(row["visits"], row["tab_stages"], strict=True):
        if (
            sample["unit"] != "us"
            or sample["columns"] != columns
            or sample["clock"] not in ("wall", "monotonic")
            or len(sample["entries"]) != 1
        ):
            raise ValueError("Unknown tab timing format")
        parts = sample["entries"][0]
        latency = sample["latency_us"]
        if (
            not isfinite(latency)
            or abs(sum(parts) - latency) > 1
            or abs(visit * 1000 - latency) > 5.001
        ):
            raise ValueError("Tab timing differs from the measured visit")
        for key, value in zip(columns, parts, strict=True):
            yield f"tab_diagnostic/{hold}ms/{key}_ms", value / 1000


# hygiene: allow-long(reason="Keep the normalized workload cases under one aggregation contract for recording and replay.")
def summarize(measurements, images):
    report = {"images": images, "unit": "ms or MiB as named", "runs": [], "summary": {}}
    samples = defaultdict(list)
    limits = {}
    seen = set()
    adapters = set()

    def add(label, build, value, goal=None):
        if build not in images:
            raise ValueError(f"No image for {build}")
        samples[label, build].append(value)
        if limits.setdefault(label, goal) != goal:
            raise ValueError(f"Incompatible targets for {label}")

    for name, filename, binary, rows in measurements:
        if name in seen:
            raise ValueError("Duplicate run")
        seen.add(name)
        if filename not in FILES or not set(binary) <= images.keys():
            raise ValueError(f"Unexpected workload or build for {name}")
        if not rows:
            raise ValueError(f"No samples in {name}")
        run = {
            "source": name,
            "work": filename,
            "images": list(binary),
            "samples": [],
        }
        report["runs"].append(run)
        for row in rows:
            build = row["build"]
            if build not in binary:
                raise ValueError(f"Missing {build} in {name}")
            if row.get("adapter"):
                adapters.add(row["adapter"])
            if filename == "results.json":
                if row.get("toggle"):
                    raise ValueError("Separate diagnostic variants from release runs")
                if row.get("executable_pages_before", 0) != 0:
                    raise ValueError("Executable was not page-cold")
                cold = "executable_pages_before" in row
                fresh = bool(row.get("fresh_cache_home"))
                mode = "cold" if cold else "warm"
                if fresh:
                    mode += "-fresh"
                if "footprints" in row:
                    mode += "-stages"
                if "pixels" in row:
                    mode += "-visible"
                task = row["task"]
                group = f"{mode}/{task}"
                # Store every launch, warm-up included, with no local paths.
                item = {
                    k: v
                    for k, v in row.items()
                    if k not in ("elapsed", "events", "pss_kib")
                }
                if "pss_kib" in row:
                    item["intel_driver_kib"] = row["pss_kib"].get("libvulkan_intel.so")
                    if "footprints" in row:
                        item["footprints"] = [dict(v) for v in row["footprints"]]
                        for stage in item["footprints"]:
                            stage["intel_driver_kib"] = stage.pop("pss_kib").get(
                                "libvulkan_intel.so"
                            )
                run["samples"].append(item)
                if row["round"] == 0:
                    continue
                empty = task == "Empty"
                ready = row["paint_ms"] if empty else row["editable_ms"]
                add(
                    group + "/ready_ms",
                    build,
                    ready,
                    None
                    if fresh or "pixels" in row
                    else (38 if cold else 30)
                    if empty
                    else (55 if task == "TenMiB.txt" else 50)
                    if cold
                    else None,
                )
                add(
                    group + "/pss_mib",
                    build,
                    row["pss"] / 1024,
                    None
                    if not empty or "pixels" in row
                    else 25
                    if fresh
                    else 20
                    if cold
                    else 19,
                )
                add(group + "/swap_mib", build, row["swap"] / 1024)
                for key in (
                    "opened_ms",
                    "gpu_submit_ms",
                    "swapchain_ms",
                    "presentation_ms",
                ):
                    if key in row:
                        add(group + "/" + key, build, row[key])
                if row.get("pixels"):
                    add(
                        group + "/pixels_ms",
                        build,
                        row["pixels"]["visible_ms"],
                        (80 if cold else 70) if empty and not fresh else None,
                    )
                for ix, footprint in enumerate(item.get("footprints", [])):
                    if (
                        ix > 2
                        or footprint.get("target_ms", [600, 5000, 30000][ix])
                        != [600, 5000, 30000][ix]
                    ):
                        raise ValueError("Unexpected residency sample time")
                    for key in ("pss", "anon", "intel_driver_kib"):
                        if footprint.get(key) is not None:
                            add(
                                f"{group}/{key}_{[600, 5000, 30000][ix]}ms_mib",
                                build,
                                footprint[key] / 1024,
                            )
                continue

            run["samples"].append(row)
            if filename == "continuous.json":
                for phase in row["phases"]:
                    if not phase["exact"]:
                        raise ValueError("Incorrect saved sequence")
                    if phase.get("period_ms") == 40:
                        timed = phase["to_viewport_us"]
                        if len(timed) != phase["keys"]:
                            raise ValueError("Missing timed intervals")
                        for t in timed:
                            # A missed interval is at least one key interval.
                            value = t / 1000 if t is not None else phase["period_ms"]
                            add(
                                f"keyboard/{row['name']}/latency_ms",
                                build,
                                value,
                                2.5 if row["name"] == "source.md" else None,
                            )
                        for t in phase.get("paint_us", []):
                            if t is not None:
                                add(f"keyboard/{row['name']}/paint_ms", build, t / 1000)
            elif filename == "md-tabs.json":
                if not row.get("timedTab"):
                    raise ValueError("Measure tab switches from the key event")
                if "tab_stages" in row:
                    for key, value in tab_splits(row):
                        add(key, build, value)
                label = "different" if row.get("varied") else "same"
                for t in row["visits"]:
                    add(
                        f"tabs/{label}/{row['paragraphs']}x{row['count']}/latency_ms",
                        build,
                        t,
                        2.5,
                    )
                add(
                    f"tabs/{label}/{row['paragraphs']}x{row['count']}/pss_mib",
                    build,
                    row["returned"]["pss"] / 1024,
                )
            elif filename == "viewport.json":
                kind = "math" if row.get("formulas") else "table"
                for t in row.get("frame_us", []):
                    add(
                        f"scroll/{kind}/frame_ms",
                        build,
                        t / 1000,
                        2.5 if kind == "table" else None,
                    )
            elif filename == "data-view.json":
                if row["round"] == 0:
                    continue
                tag = f"data/{row['name']}"
                add(tag + "/ready_ms", build, row["ready_ms"])
                add(tag + "/pss_mib", build, row["pss_kib"] / 1024)
                for t in row.get("frame_us", []):
                    add(tag + "/frame_ms", build, t / 1000)
            elif filename == "trace-view.json":
                if not row["last_event_verified"]:
                    raise ValueError("Failed to navigate to the last event")
                long = row["name"] == "large-history.jsonl"
                if long and not row["tail_edit_verified"]:
                    raise ValueError("Missing byte-for-byte edit and undo")
                # Like synthetic startup, trajectory round zero warms the
                # caches. Its exactness checks and raw observations stay in runs.
                if row["round"] == 0:
                    continue
                label = "varied" if row.get("varied") else "repeating"
                tag = f"trajectory/{label}/{row['name']}"
                for t in row.get("frame_us", []):
                    add(tag + "/frame_ms", build, t / 1000)
                add(tag + "/ready_ms", build, row["ready_ms"], 150 if long else None)
                add(
                    tag + "/pss_mib",
                    build,
                    row["pss_kib"] / 1024,
                    145 if long else None,
                )
                if row.get("preview_ms") is not None:
                    add(tag + "/preview_ms", build, row["preview_ms"])
    if len(adapters) > 1:
        raise ValueError("GPU changed across measurements")
    report["gpu"] = next(iter(adapters), None)
    for (label, build), values in sorted(samples.items()):
        report["summary"].setdefault(label, {})[build] = stats(values, limits[label])
    return report


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--current", type=Path, default=Path("dist/violet"))
    p.add_argument("--baseline", type=Path)
    p.add_argument("--out", type=Path)
    p.add_argument(
        "--accept-020",
        action="store_true",
        help="Validate complete runs and evaluate the 14 workstation goals",
    )
    p.add_argument("directories", nargs="+", type=Path)
    args = p.parse_args()
    inputs = {"current": image(args.current)}
    if args.baseline:
        inputs["baseline"] = image(args.baseline)
    combined = combine(args.directories, inputs)
    if args.accept_020:
        from acceptance import evaluate, verify_order

        verify_order(combined["runs"])
        combined["acceptance"] = evaluate(combined)
        result = combined["acceptance"]
        print(f"Workstation 0.2 targets: {result['met']}/{result['total']}")
    if args.out:
        with args.out.open("x", encoding="utf-8") as f:
            json.dump(combined, f, ensure_ascii=False, separators=(",", ":"))
            f.write("\n")
    for label, group in combined["summary"].items():
        print(
            label,
            " ".join(
                f"{key} {r['n']} × median {r['median']:.3f} P95 {r['p95']:.3f} P99 {r['p99']:.3f} max {r['max']:.3f}"
                for key, r in group.items()
            ),
        )
