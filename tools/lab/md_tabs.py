"""Check warm tab revisits and count layout work in an isolated desktop."""

import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from desktop import Window, x


def resident(pid):
    raw = Path(f"/proc/{pid}/smaps_rollup").read_bytes()
    pss = re.search(rb"^Pss:\s*(\d+)\s+kB", raw, re.M)
    return int(pss[1]) * 1024


def run(exe):
    if "xvfb-run" not in os.getenv("XAUTHORITY", ""):
        raise ValueError("Use an isolated Xvfb display")
    with tempfile.TemporaryDirectory(prefix="strelitzia-revisit-") as root:
        d = Path(root)
        cache = d / "cache"
        cache.mkdir()
        files = []
        for number in range(10):
            path = d / f"Tab{number}.md"
            path.write_text(
                f"# Note {number}\n\n"
                + "".join(
                    f"正文 {i} **观察** 和 [链接](example-{number}-{i}.md) 与 `code`。\n\n"
                    for i in range(2048)
                ),
                encoding="utf8",
                newline="\n",
            )
            files.append(path)
        win = Window(exe, d, files, cache)
        try:
            win.focus()
            win.until(lambda: win.events.count("buffer ready") >= 10)
            win.wait("editor ready")
            for _ in files:
                x("key", "ctrl+Tab")
                time.sleep(0.12)
            win.sync()
            before = resident(win.app.pid)
            visited = []
            samples = []
            for _ in files:
                mark = len(win.events)
                x("key", "ctrl+Tab")
                win.until(lambda: "viewport shaped=" in win.events[mark:])
                data = re.search(
                    r"viewport shaped=(\d+) grids=(\d+) paint_us=(\d+)", win.events[mark:]
                )
                if not data:
                    raise ValueError("Missing paint metrics")
                samples.append(
                    {"shaped": int(data[1]), "grids": int(data[2]), "paint_us": int(data[3])}
                )
                x("key", "--delay", "32", "ctrl+Home", "shift+End", "ctrl+c")
                heading = subprocess.check_output(
                    ["xclip", "-selection", "clipboard", "-o"], timeout=3
                )
                visited.append(heading)
                time.sleep(0.03)
                win.sync()
            if set(visited) != {f"# Note {i}".encode() for i in range(10)}:
                raise ValueError("Tab revisit did not identify all 10 sources")
            return {
                "visits": samples,
                "pss_before_bytes": before,
                "pss_after_bytes": resident(win.app.pid),
                "tabs": len(visited),
                "evictions": win.events.count("projection evicted"),
                "scope": "Xvfb, first viewport paint duration on each warm revisit. Excludes tab dispatch, GPU and presentation.",
            }
        finally:
            win.close()


if __name__ == "__main__":
    print(json.dumps(run(Path(sys.argv[1]).resolve())))
