"""Run one synthetic interaction in an isolated Linux desktop, plus a short paired probe."""

import argparse
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from pathlib import Path
from statistics import median

ROOT = Path(__file__).resolve().parents[2]
SAMPLE = ROOT / "docs/example/Spiral/Spiral-study.pdf"


def assess(pairs):
    """Only flag a large, consistent signal. These are not confidence intervals."""
    if len(pairs) < 2:
        return "insufficient"
    differences = [row["current"] - row["baseline"] for row in pairs]
    threshold = max(5.0, median(r["baseline"] for r in pairs) * 0.25)
    if abs(median(differences)) <= threshold:
        return "no large signal" if max(map(abs, differences)) <= threshold else "inconclusive"
    direction = 1 if median(differences) > 0 else -1
    if len(pairs) < 4 or sum(d * direction > 0 for d in differences) * 4 < len(pairs) * 3:
        return "inconclusive"
    return "possible slowdown" if direction == 1 else "possible speedup"


def x(*args):
    return subprocess.check_output(["xdotool", *args], timeout=3, text=True).strip()


class Window:
    def __init__(self, exe, directory, files, cache, scale=None, *, bgra=False, driver=None, copy_uploads=False):
        self.base = directory
        self.events = ""
        self.log = (directory / "trace").open("w+b", buffering=0)
        self.cursor = 0
        env = {k: v for k, v in os.environ.items() if not k.startswith(("VIOLET_", "GPUI_"))}
        for name in ("WAYLAND_DISPLAY", "SSH_AUTH_SOCK", "SSH_ASKPASS", "XDG_CONFIG_DIRS"):
            env.pop(name, None)
        for name in (
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_STATE_HOME",
            "XDG_DATA_HOME",
            "XDG_RUNTIME_DIR",
        ):
            env[name] = str(directory)
        env["XDG_CACHE_HOME"] = str(cache)
        env["VIOLET_TRACE"] = "1"
        env["VIOLET_WORK_EVENTS"] = "1"
        if scale is not None:
            env["GPUI_X11_SCALE_FACTOR"] = str(scale)
        if bgra:
            env["VIOLET_PDF_BGRA"] = "1"
        if copy_uploads:
            env["VIOLET_COPY_UPLOADS"] = "1"
        if driver is None:
            env["LIBGL_ALWAYS_SOFTWARE"] = "1"
            icd = next(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"), None)
        else:
            env.pop("LIBGL_ALWAYS_SOFTWARE", None)
            icd = driver
        if icd:
            env["VK_DRIVER_FILES"] = str(icd)
        self.start = time.monotonic()
        self.app = subprocess.Popen(
            [exe, *files],
            env=env,
            cwd=directory,
            stdin=subprocess.DEVNULL,
            stdout=self.log,
            stderr=subprocess.STDOUT,
        )
        self.output = (directory / "trace").open("rb")

    def sync(self):
        self.events += re.sub(r"\x1b\[[0-9;]*m", "", self.output.read().decode(errors="replace"))
        if "panicked" in self.events or self.app.poll() is not None:
            raise RuntimeError("Window stopped: " + self.events[-600:])

    def until(self, condition, timeout=7):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            self.sync()
            if condition():
                return
            time.sleep(0.012)
        raise TimeoutError("Desktop condition was not met: " + self.events[-420:])

    def wait(self, marker, since=0):
        self.until(lambda: marker in self.events[since:])

    def focus(self):
        self.wait("window drawn")
        window = x("search", "--sync", "--onlyvisible", "--pid", str(self.app.pid)).splitlines()[0]
        x("windowfocus", "--sync", window)
        return window

    def close(self):
        if self.app.poll() is None:
            self.app.terminate()
            try:
                self.app.wait(timeout=1)
            except subprocess.TimeoutExpired:
                self.app.kill()
                self.app.wait()
        self.output.close()
        self.log.close()


def storage_profile(exe):
    name = subprocess.check_output([exe, "--profile-name"], timeout=3, text=True).strip()
    if name not in ("violet", "violet-md-native"):
        raise ValueError("Unknown storage profile")
    return name


def interaction(exe, area, private, cache):
    with tempfile.TemporaryDirectory(dir=private) as folder:
        d = Path(folder)
        settings = d / storage_profile(exe)
        settings.mkdir()
        (settings / "settings.toml").write_text('theme = "dark"\npdf_continuous = true\n')
        workspace = d / "workspace"
        workspace.mkdir()
        file = workspace / "fixture.txt"
        original = "中🌱\nreview alpha\n".encode()
        file.write_bytes(original)
        if area == "reader":
            file = d / "sample.pdf"
            shutil.copyfile(SAMPLE, file)
            original = file.read_bytes()
        elif area == "data":
            file = d / "fixture.csv"
            original = b"field,value\nentry,7\n"
            file.write_bytes(original)
        elif area == "trace":
            file = d / "rollout.jsonl"
            shutil.copyfile(ROOT / "docs/traces/rollout.jsonl", file)
            original = file.read_bytes()
        if area == "search":
            (workspace / "notebook.md").write_text("other bytes\n", encoding="utf-8")
        win = Window(exe, d, [file] if area != "search" else [workspace, file], cache)
        try:
            win.focus()
            if area == "reader":
                win.wait("buffer ready")
                x("key", "ctrl+alt+q")
                win.wait("PDF text layer")
                mark = len(win.events)
                x("key", "ctrl+alt+Page_Down")
                win.until(lambda: re.search(r"PDF text layer.*page=2", win.events[mark:]))
                x("key", "--delay", "50", *(["ctrl+alt+equal"] * 3))
                win.wait("tile ready", mark)
                # Read-to-write integration on a real page, with no writes to the book.
                x("key", "ctrl+alt+u")
                win.wait("Inserted reading reference")
                win.wait("editor ready")
                x("key", "--delay", "60", "ctrl+a", "ctrl+c")
                link = subprocess.check_output(
                    ["xclip", "-selection", "clipboard", "-o"], timeout=2
                )
                if b"@books/sample.pdf#page=2" not in link or os.fsencode(str(d)) in link:
                    raise RuntimeError("Missing or non-portable page citation")
                x("key", "--delay", "50", "ctrl+z", "ctrl+shift+z")
            elif area == "search":
                win.wait("editor ready")
                x("key", "ctrl+shift+f")
                x("type", "--delay", "12", "alpha")
                win.until(lambda: re.search(r"workspace results.*hits=1.*ready=true", win.events))
            elif area in ("data", "trace"):
                win.wait("data viewport" if area == "data" else "trajectory viewport")
                mark = len(win.events)
                x("key", "ctrl+e")
                win.wait("viewport shaped=", mark)
                x("key", "--delay", "50", "ctrl+a", "ctrl+c")
                source = subprocess.check_output(
                    ["xclip", "-selection", "clipboard", "-o"], timeout=2
                )
                if source != original:
                    raise RuntimeError("Source view and input differ")
            else:
                win.wait("editor ready")
                x("key", "ctrl+End", "q", "ctrl+s")
                win.until(lambda: file.read_bytes() == original + b"q")
                x("key", "ctrl+z", "ctrl+s")
                win.until(lambda: file.read_bytes() == original)
            if file.read_bytes() != original:
                raise RuntimeError("Synthetic file did not round-trip")
            win.sync()
            return {
                "case": area,
                "unchanged": True,
                "events": len(win.events.splitlines()),
                "work": work_counts(win.events),
                "accesses": accesses(win.events),
            }
        finally:
            win.close()


def accesses(log):
    rows = re.findall(
        r"page-access owner=(\d+) page=(\d+) bytes=(\d+) cost=(\d+) visible=([01])", log
    )
    return [[int(v) for v in row] for row in rows]


def work_counts(log):
    # Only accept integer counters. Never copy messages, paths, clipboard or text into reports.
    counts = {}
    for key, value in re.findall(r"work_(\w+)=([0-9]+)", log):
        counts[key] = counts.get(key, 0) + int(value)
    for value in re.findall(r"viewport shaped=(\d+)", log):
        counts["shaped"] = counts.get("shaped", 0) + int(value)
    return counts


MARKERS = {
    "startup": ("window drawn",),
    "reader": ("window drawn", "PDF page ready"),
    "edit": ("window drawn", "editor ready"),
    "search": ("workspace results",),
    "data": ("window drawn", "data viewport"),
    "trace": ("window drawn", "trajectory viewport"),
}


def trial(exe, private, cache, area):
    """Same input for both images. No warm/cold or visible-pixel inference."""
    with tempfile.TemporaryDirectory(dir=private) as raw:
        d = Path(raw)
        files = []
        if area == "reader":
            files = [d / "study.pdf"]
            shutil.copyfile(SAMPLE, files[0])
        elif area == "trace":
            files = [d / "rollout.jsonl"]
            shutil.copyfile(ROOT / "docs/traces/rollout.jsonl", files[0])
        elif area == "data":
            files = [d / "readings.csv"]
            files[0].write_text("a,b\n1,2\n" * 128)
        elif area in ("edit", "search"):
            notes = d / "project"
            notes.mkdir()
            note = notes / "note.md"
            note.write_text("# Notebook\n\nMixed 中文\n\n" * 64, encoding="utf-8")
            files = [note]
            if area == "search":
                for i in range(12):
                    (notes / f"file-{i}.txt").write_text("needle\n" + "0123456789\n" * 50)
                files = [notes, note]
        win = Window(exe, d, files, cache)
        try:
            start = win.start
            if area == "search":
                win.focus()
                win.wait("editor ready")
                x("key", "ctrl+shift+f")
                start = time.monotonic()
                x("type", "--delay", "8", "needle")
                win.until(lambda: re.search(r"workspace results.*hits=12.*ready=true", win.events))
            else:
                for marker in MARKERS[area]:
                    win.wait(marker)
            return round((time.monotonic() - start) * 1000, 2)
        finally:
            win.close()


def compare(current, baseline, private, cache, deadline, area="startup"):
    pairs = []
    for i in range(6):
        if (
            i >= 2
            and i % 2 == 0
            and (assess(pairs) == "no large signal" or time.monotonic() + 4 >= deadline)
        ):
            break
        order = [("baseline", baseline), ("current", current)]
        if i % 2:
            order.reverse()
        pairs.append({name: trial(exe, private, cache, area) for name, exe in order})
    return {
        "scope": "Xvfb software rendering, "
        + ("query injection" if area == "search" else "process spawn")
        + " to "
        + " + ".join(MARKERS[area])
        + " observed in logs, ms. 12 ms polling. No visible-pixel claim.",
        "pairs": pairs,
        "signal": assess(pairs),
        "summary": {
            k: {"median": median(v), "min": min(v), "max": max(v)}
            for k in pairs[0]
            if (v := [row[k] for row in pairs])
        },
    }


def main():
    p = argparse.ArgumentParser()
    p.add_argument("exe", type=Path)
    p.add_argument("area", choices=sorted(MARKERS))
    p.add_argument("--baseline", type=Path)
    p.add_argument("--seconds", type=float, default=20)
    args = p.parse_args()
    if "xvfb-run" not in os.environ.get("XAUTHORITY", "") or not os.environ.get("DISPLAY"):
        p.error("Use the private X server launched by tools/dev.py")
    with tempfile.TemporaryDirectory(prefix="strelitzia-ui-") as td:
        private = Path(td)
        cache = private / "cache"
        cache.mkdir()
        result = interaction(args.exe, args.area, private, cache)
        if args.baseline:
            result.update(
                compare(
                    args.exe,
                    args.baseline,
                    private,
                    cache,
                    time.monotonic() + args.seconds,
                    args.area,
                )
            )
        print(json.dumps(result))


if __name__ == "__main__":
    main()
