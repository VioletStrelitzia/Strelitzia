"""Local paired measurements. Independent executables, no installation or publication."""

from __future__ import annotations

import json
import os
import platform
import re
import shutil
import statistics
import sys

from .build import ROOT, Run, digest, save_report
from .markdown import RESULTS, ensure_budget
from .md_large import optimized
from .md_trials import ENGINES, TRIAL, check_host, sources


def parse(raw, kind):
    data = {}
    for row in raw.decode("utf8").splitlines():
        name, body = row.split(" ", 1)
        if body.startswith("bytes="):
            group = name
            data[group] = {"bytes": int(body.split("=")[1])}
        elif kind == "time":
            data[group][name] = json.loads(body.removeprefix("ns="))
        else:
            counts = {k: int(v) for k, v in re.findall(r"(\w+)=(\d+)", body)}
            if not {"peak_bytes", "result_bytes"} <= counts.keys():
                raise ValueError("Incomplete allocator readings")
            data[group][name] = counts
    if set(data) != {"note", "mixed", "table", "prose"}:
        raise ValueError("Unexpected fixture set")
    return data


def need_more(samples):
    # Small differences are below the scope of this diagnostic. A large or
    # contradictory pair gets another AB/BA while a time budget remains.
    for group, op in [
        ("mixed", "document"),
        ("table", "document"),
        ("mixed", "edit"),
        ("prose", "parser"),
    ]:
        delta = []
        for p in samples:
            before, after = [statistics.median(p[k][group][op]) for k in ENGINES]
            delta.append(after / before - 1)
        if max(map(abs, delta)) > 0.15 and (len(samples) < 4 or min(delta) < 0 < max(delta)):
            return True
    return False


def pin_cpu(cpu):
    prefix = []
    if cpu is not None:
        if not hasattr(os, "sched_getaffinity") or cpu not in os.sched_getaffinity(0):
            raise ValueError("Select an available Linux CPU or omit --cpu")
        prefix = ["taskset", "-c", str(cpu)]
    return prefix


def collect(cpu=None):
    run = Run(235)
    prefix = pin_cpu(cpu)
    stamp = sources()
    tools = {k: optimized(run, k) for k in ENGINES}
    summary = {
        "source_sha256": stamp,
        "cpu": cpu,
        "architecture": platform.machine(),
        "programs": {k: digest(v) for k, v in tools.items()},
        "pairs": [],
        "heap": {},
        "replay": {},
        "cancellation": {},
    }
    for i in range(6):
        pair = {}
        for k in ENGINES[:: 1 if i % 2 == 0 else -1]:
            raw = run.run(f"timing pair {i + 1} · {k}", *prefix, tools[k], capture=True)
            pair[k] = parse(raw, "time")
        for group in pair["reference"]:
            if pair["reference"][group]["bytes"] != pair["native"][group]["bytes"]:
                raise ValueError("Different sample sizes")
        summary["pairs"].append(pair)
        if i % 2 == 1 and (not need_more(summary["pairs"]) or run.remaining() < 10):
            break
    for k in ENGINES:
        summary["heap"][k] = parse(
            run.run("heap · " + k, *prefix, tools[k], "--heap", capture=True), "heap"
        )
        for key, flag in (("replay", "--replay"), ("cancellation", "--cancel")):
            out = run.run(key + " · " + k, *prefix, tools[k], flag, capture=True)
            summary[key][k] = [json.loads(line) for line in out.splitlines()]
        rows = summary["replay"][k]
        if (
            len(rows) != 8
            or rows[-1]["case"] != "cool"
            or any(r["fallback"] != "None" for r in rows[:-1])
        ):
            raise ValueError("Incomplete replay")
        if rows[-1]["after_weight"] * 4 > rows[-1]["rebuilt_weight"] * 5:
            raise ValueError("Cold pages are still expanded")
    if sources() != stamp:
        raise ValueError("Kernel source changed during measurement")
    save_report(RESULTS / "cost.json", summary)
    print(len(summary["pairs"]), "alternating pairs ·", RESULTS.name + "/cost.json")
    ensure_budget()


def desktop():
    """Measured separately from compilation. Use Xvfb with the software renderer."""
    run = Run(180)
    if not sys.platform.startswith("linux"):
        raise RuntimeError("Linux only")
    env = dict(run.env, DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent-strelitzia-bus")
    env.pop("WAYLAND_DISPLAY", None)
    for program in ("xvfb-run", "xdotool", "xclip", "import"):
        if not shutil.which(program, path=env.get("PATH")):
            raise RuntimeError("Missing " + program)
    stamp = sources()
    base = TRIAL / "linux-x64"
    meta = check_host(base, "linux-x64", stamp)
    programs = {k: base / k / "violet" for k in ENGINES}

    def call(name, *args, screen="1440x1000"):
        out = run.run(
            name,
            "xvfb-run",
            "-a",
            "-s",
            f"-screen 0 {screen}x24 -noreset -nolisten tcp",
            sys.executable,
            "-B",
            ROOT / "tools/lab" / (name + ".py"),
            *args,
            capture=True,
            env=env,
        )
        return json.loads(out.splitlines()[-1])

    result = {
        "source_sha256": stamp,
        "programs": {k: meta["engines"][k]["sha256"] for k in ENGINES},
    }
    result["pixels"] = call("md_visual", *programs.values(), screen="2660x1860")
    result["windows"] = {}
    result["tabs"] = []
    for i in range(2):
        pair = {}
        for k in ENGINES[:: 1 if i % 2 == 0 else -1]:
            # Two separately launched walks give at least 120 events per
            # family without assuming the first engine always runs first.
            pair[k] = call("md_desktop", programs[k], "--events", "64")
        for k in ENGINES:
            data = result["windows"].setdefault(k, [])
            data.append(pair[k])
        result["tabs"].append(
            {k: call("md_tabs", programs[k]) for k in ENGINES[:: 1 if i % 2 else -1]}
        )
    for k, rows in result["windows"].items():
        for name in ("input", "scroll"):
            values = [us for r in rows for us in r[name]["us"]]
            if len(values) < 120:
                raise ValueError("Not enough viewport callbacks")
            print(k, name, len(values), "events, median", statistics.median(values), "µs")
    if sources() != stamp:
        raise ValueError("Source changed during desktop run")
    save_report(RESULTS / "desktop.json", result)
    ensure_budget()
