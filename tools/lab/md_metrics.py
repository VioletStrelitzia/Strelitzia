"""Allocation decoding and isolated desktop checks."""

from __future__ import annotations

import json
import os
import re
import shutil
import statistics
import sys

from .build import ROOT, Run, save_report
from .markdown import RESULTS, ensure_budget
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


def pin_cpu(cpu):
    prefix = []
    if cpu is not None:
        if not hasattr(os, "sched_getaffinity") or cpu not in os.sched_getaffinity(0):
            raise ValueError("Select an available Linux CPU or omit --cpu")
        prefix = ["taskset", "-c", str(cpu)]
    return prefix


def desktop():
    """Measured separately from compilation. Use Xvfb with the software renderer."""
    run = Run(180)
    if not sys.platform.startswith("linux"):
        raise RuntimeError("Linux only")
    env = dict(
        run.env, DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent-strelitzia-bus"
    )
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
    result["windows"] = {
        "native": [
            call("md_desktop", programs["native"], "--events", "64") for _ in range(2)
        ]
    }
    result["tabs"] = [{"native": call("md_tabs", programs["native"])} for _ in range(2)]
    for name in ("input", "scroll"):
        values = [us for r in result["windows"]["native"] for us in r[name]["us"]]
        if len(values) < 120:
            raise ValueError("Not enough viewport callbacks")
        print(name, len(values), "events, median", statistics.median(values), "µs")
    if sources() != stamp:
        raise ValueError("Source changed during desktop run")
    save_report(RESULTS / "desktop.json", result)
    ensure_budget()
