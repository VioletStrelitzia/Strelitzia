"""Synthetic Markdown dispatch-to-viewport measurements. No private sessions."""

import argparse
import json
import math
import os
import re
import subprocess
import tempfile
import time
from pathlib import Path
from statistics import median

from desktop import Window, work_counts, x, compare


def measure(exe, count):
    with tempfile.TemporaryDirectory(prefix="strelitzia-md-") as tmp:
        d = Path(tmp)
        cache = d / "cache"
        cache.mkdir()
        profile = subprocess.check_output([exe, "--profile-name"], timeout=3, text=True).strip()
        if profile not in ("violet", "violet-md-reference", "violet-md-native"):
            raise ValueError("Unexpected state namespace")
        settings = d / profile
        settings.mkdir()
        (settings / "settings.toml").write_text(
            'width="focus"\ntheme="dark"\nlanguage="zh-CN"\n', encoding="utf8"
        )
        unit = "## 观测笔记\n\n**说明。**普通中文 **行内** 文字。点击 [标题](#观测笔记)。\n\n- [ ] 记录\n\n"
        file = d / "note.md"
        original = ("起始段落\n\n" + unit * int(1048576 / len(unit.encode()))).encode()
        file.write_bytes(original)
        window = Window(exe, d, [file], cache)
        try:
            wid = window.focus()
            window.wait("editor ready")
            window.wait("Markdown update", 0)
            x("mousemove", "--window", wid, "535", "275")

            def repeats(k, kind):
                for start in range(0, count, 30):
                    n = min(30, count - start)
                    if kind == "input":
                        x("type", "--delay", "36", "x" * n)
                    else:
                        x("click", "--repeat", str(n), "--delay", "35", k)
                    time.sleep(0.06)
                    window.sync()
                pat = 'editor response kind="?' + kind + r'"? delta_us=(\d+)'
                window.until(lambda: len(re.findall(pat, window.events)) >= count, timeout=5)
                values = [int(x) for x in re.findall(pat, window.events)]
                result = {
                    "us": values,
                    "median_us": median(values),
                    "max_us": max(values),
                }
                if len(values) >= 120:
                    result["p95_us"] = sorted(values)[math.ceil(0.95 * len(values)) - 1]
                return result

            data = {"input": repeats("x", "input")}
            x("key", "ctrl+s")
            window.until(lambda: file.read_bytes() == b"x" * count + original)
            data["scroll"] = repeats("5", "scroll")
            x("key", "ctrl+Home", "ctrl+a", "ctrl+c")
            copied = subprocess.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=3)
            if copied != file.read_bytes():
                raise RuntimeError("Copy lost source bytes")
            data["work"] = work_counts(window.events)
            data["stages"] = len(re.findall("Markdown foreground ready", window.events))
            data["scope"] = (
                "Xvfb software renderer. Application input or scroll callback to completed viewport paint callback, not external pixels."
            )
            return data
        finally:
            window.close()


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("exe", type=Path)
    p.add_argument("--events", type=int, default=120)
    p.add_argument("--baseline", type=Path)
    p.add_argument("--seconds", type=float, default=20)
    a = p.parse_args()
    if not os.getenv("DISPLAY") or "xvfb-run" not in os.environ.get("XAUTHORITY", ""):
        p.error("Use a private Xvfb display")
    result = measure(a.exe.resolve(strict=True), a.events)
    if a.baseline:
        with tempfile.TemporaryDirectory(prefix="strelitzia-md-pair-") as temp:
            base = Path(temp)
            cache = base / "cache"
            cache.mkdir()
            result["paired"] = compare(
                a.exe, a.baseline, base, cache, time.monotonic() + a.seconds, "edit"
            )
    print(json.dumps(result))
