"""Exercise Windows path identities and per-file commits on a private Wine desktop."""

import os
import re
import subprocess
from pathlib import Path
from time import sleep


def exercise_review(wine, binary, drive, wait_until, number=1):
    assert drive == Path(os.environ["WINEPREFIX"]) / "drive_c"
    work = drive / f"检索 样例 {number}"
    work.mkdir()
    first, second = work / "a-记录.md", work / "b-记录.txt"
    before = "\ufeff测量 🐇 oldtag1 oldtag2\r\n".encode()
    other = "oldtag3 🐇\n".encode()
    first.write_bytes(before)
    second.write_bytes(other)
    log = drive / "workspace.log"

    def read_log():
        return re.sub(r"\x1b\[[\d;]*m", "", log.read_text("utf-8", errors="replace"))

    def x(*args):
        return subprocess.check_output(["xdotool", *args], text=True, timeout=5).strip()

    def key(*chords):
        for chord in chords:
            x("key", "--clearmodifiers", chord)
            sleep(0.23)

    def save(doc, old, *outcomes):
        def finished():
            try:
                raw = doc.read_bytes()
            except FileNotFoundError:
                return False
            if raw != old and raw not in outcomes:
                raise AssertionError("Unexpected intermediate contents")
            return raw in outcomes

        key("ctrl+s")
        wait_until(finished, "Wrong saved bytes for " + doc.name)
        wait_until(
            lambda: not list(work.glob(".violet-save-*")), "Previous file left behind"
        )
        return doc.read_bytes()

    with log.open("wb") as output:
        app = subprocess.Popen(
            [wine, binary, "C:\\" + work.name],
            cwd=drive,
            stdout=output,
            stderr=subprocess.STDOUT,
        )
        try:

            def marker(value, offset=0):
                wait_until(
                    lambda: app.poll() is not None or value in read_log()[offset:],
                    "Missing Windows event " + value,
                )
                assert app.poll() is None, read_log()[-700:]

            marker("window drawn")
            sleep(0.7)
            window = x("search", "--onlyvisible", "--name", "^(Violet|Strelitzia)$").splitlines()[0]
            x("windowfocus", "--sync", window)
            key("ctrl+shift+h")
            x("type", "--delay", "24", "oldtag")
            marker("workspace results hits=3 files=2 ready=true")
            key("Tab")
            start = len(read_log())
            x("type", "--delay", "24", "newtag")
            marker("workspace results hits=3 files=2 ready=true", start)
            sleep(0.3)
            # The middle hit belongs to the two-hit file in either traversal order.
            key("Down", "alt+x", "ctrl+Return")
            marker("workspace applied n=2 count=2")
            assert first.read_bytes() == before and second.read_bytes() == other
            changed = save(
                first,
                before,
                before.replace(b"oldtag1", b"newtag1"),
                before.replace(b"oldtag2", b"newtag2"),
            )
            assert second.read_bytes() == other
            key("ctrl+z")
            save(first, changed, before)
            key("ctrl+Tab")
            changed = save(second, other, other.replace(b"oldtag", b"newtag"))
            assert first.read_bytes() == before
            key("ctrl+z")
            save(second, changed, other)
            key("alt+F4")
            code = app.wait(timeout=15)
            raw = read_log()
            if code or "panicked" in raw:
                panic = raw.find("panicked")
                detail = raw[max(0, panic - 180):panic + 1500] if panic >= 0 else raw[-1400:]
                raise AssertionError(f"Review exit {code} after both undo checks\n{detail}")
            assert first.read_bytes() == before and second.read_bytes() == other
        finally:
            if app.poll() is None:
                app.kill()
                app.wait()
    print(
        "PASS Windows checked hits, buffered batch, manual saves, exact per-file undo",
        flush=True,
    )
