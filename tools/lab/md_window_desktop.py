"""Real GPUI open, jump, copy, undo, save and reopen on synthetic local Markdown."""

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from desktop import Window, x


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").digest()


def fixture(path, size):
    unit = (
        "## 位置\r\n\r\n**说明。**文字 [本章](a.md) $x$\r\n\r\n"
        + "这是有中英文与 Emoji 的样本，供 **Marker** 定位。🌻\r\n\r\n" * 14
    ).encode()
    header = b"\xef\xbb\xbf# Front\r\n\r\n"
    end = "\r\n\r\n# 尾章\r\n\r\nBack **末尾**.".encode()
    payload = size - len(header) - len(end)
    n, tail = divmod(payload, len(unit))
    with path.open("xb") as f:
        f.write(header)
        page = unit * 128
        for _ in range(n // 128):
            f.write(page)
        f.write(unit * (n % 128))
        f.write(b"z" * tail)
        f.write(end)
    if path.stat().st_size != size:
        raise ValueError("Unexpected fixture size")
    return end.split(b"\r\n")[-1]


def large(exe, size):
    with tempfile.TemporaryDirectory(prefix="strelitzia-window-") as tmp:
        base = Path(tmp)
        cache = base / "cache"
        cache.mkdir()
        file = base / "large.md"
        tail = fixture(file, size)
        original = checksum(file)
        win = Window(exe, base, [file], cache)

        def complete(since=0):
            win.until(
                lambda: re.search(r"Markdown window.*complete=true", win.events[since:]), timeout=18
            )

        def last():
            mark = len(win.events)
            x("key", "ctrl+End")
            complete(mark)
            x("key", "shift+Home", "ctrl+c")
            return subprocess.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=3)

        try:
            win.focus()
            win.wait("editor ready")
            complete()
            if last() != tail:
                raise ValueError("Wrong content at end of viewport")
            # Replace one ASCII byte so an exactly 100 MiB fixture remains editable on reopen.
            x("key", "End", "shift+Left", "q", "ctrl+z", "ctrl+shift+z")
            x("key", "shift+Home", "ctrl+c")
            copied = subprocess.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=3)
            if copied != tail[:-1] + b"q" or checksum(file) != original:
                raise ValueError("Edit history mismatch or unexpected automatic save")

            def saved():
                with file.open("rb") as f:
                    f.seek(-1, 2)
                    return f.read() == b"q" and file.stat().st_size == size

            x("key", "ctrl+s")
            win.until(saved, timeout=12)
            with file.open("rb") as f:
                expected = hashlib.sha256()
                remaining = size - 1
                while remaining:
                    chunk = f.read(min(remaining, 1 << 20))
                    if not chunk:
                        raise ValueError("Missing saved body")
                    expected.update(chunk)
                    remaining -= len(chunk)
                expected.update(tail[-1:])
                if expected.digest() != original or f.read() != b"q":
                    raise ValueError("Saved bytes mismatch")
            win.sync()
            scans = [int(n) for n in re.findall(r"work_window_scan=(\d+)", win.events)]
            if len(scans) < 3 or scans[0] >= size // 2 or scans[2] != 0:
                raise ValueError(f"Expected bounded preview, single scan and cached jump: {scans}")
        finally:
            win.close()
        win = Window(exe, base, [file], cache)
        try:
            win.focus()
            win.wait("editor ready")
            complete()
            if last() != tail[:-1] + b"q":
                raise ValueError("Reopened tail mismatch")
        finally:
            win.close()
        return {
            "bytes": size,
            "scanned": scans,
            "undo_redo": True,
            "manual_save": True,
            "bom_crlf": True,
            "reopened": True,
        }


if __name__ == "__main__":
    if "xvfb-run" not in os.getenv("XAUTHORITY", ""):
        raise SystemExit("Use an isolated Xvfb display")
    print(json.dumps(large(Path(sys.argv[1]).resolve(), int(sys.argv[2]))))
