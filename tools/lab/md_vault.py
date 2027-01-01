"""Opt-in Linux exercise. The parent owns every copy, including on timeout."""

import hashlib
import json
import os
import re
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

COUNT = 24
TAB_COUNT = 10


def signature(raw):
    # X11 clipboard implementations may normalize line endings. The save
    # and undo checks below always compare the exact bytes, including BOM.
    return hashlib.sha256(
        raw.removeprefix(b"\xef\xbb\xbf").replace(b"\r\n", b"\n")
    ).digest()


def fixtures(source):
    # Keep only short editable UTF-8 notes without image dependencies.
    # A plain paragraph between quoted breaks stresses the long-container path.
    targets = []
    choices = []
    for key, raw, s in source.copies():
        if len(raw) > 256 << 10 or "![" in s or "\x00" in s:
            continue
        lines = s.removeprefix("\ufeff").splitlines()
        rows = [
            n
            for n, line in enumerate(lines)
            if 0 < n < len(lines) - 1
            and line.startswith("> ")
            and lines[n - 1] in (">", "> ")
            and lines[n + 1] in (">", "> ")
            and 5 <= len(line) <= 19
            and line[2].isalpha()
            and not re.search(r"[$*|\[\]<~:`]", line)
        ]
        if rows:
            targets.append((len(rows), key, rows[len(rows) // 2], raw))
        if len(raw) >= 2000:
            choices.append((key, raw, s, signature(raw)))
    if not targets:
        raise ValueError("No short paragraph between quoted breaks in the sample")
    _, _, line, typing = max(targets)
    selected = {}
    for pattern in (
        r"^> ",
        r"^[ \t]+[-+*] ",
        r"\$\$",
        r"^\|",
        r"^```",
        r"^#{1,6} ",
        r"\[\[",
        r"\r\n",
        r"\*\*",
        r"\S",
    ):
        scores = (
            (len(re.findall(pattern, s, re.MULTILINE)), len(raw), key, token, raw)
            for key, raw, s, token in choices
            if token not in selected
        )
        winner = max(scores, default=None)
        if winner is None:
            raise ValueError(
                "Need ten distinct notes of at least 2,000 bytes without embeds"
            )
        selected[winner[3]] = winner[4]
    return typing, line, list(selected.values())


def compare(run, current, baseline, *, fixed=False):
    from .build import digest, save_report
    from .markdown import RESULTS
    from .md_samples import PrivateCopies, local_vault

    if os.getenv("GITHUB_ACTIONS") or sys.platform != "linux":
        raise ValueError("The private desktop probe is only available locally on Linux")
    programs = [p.resolve(strict=True) for p in (current, baseline) if p]
    if any(
        subprocess.check_output([p, "--markdown-engine"], timeout=5).strip()
        != b"native"
        for p in programs
    ):
        raise ValueError("Use native host builds for the baseline and current window")
    hashes = [digest(p) for p in programs]
    if len(set(hashes)) != len(hashes):
        raise ValueError("Select distinct programs")
    env = dict(run.env, DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent-md-bus")
    for key in ("STRELITZIA_VAULT", "WAYLAND_DISPLAY", "STRELITZIA_PIXEL_DIR"):
        env.pop(key, None)
    copies = PrivateCopies(local_vault(), focused=True)
    results = []
    try:
        data, line, tabs = fixtures(copies)
        # The child knows only generated filenames. It cannot accidentally
        # point a save, a recovery journal or a clipboard read at the vault.
        for index in [1, 0, 0, 1] if baseline else [0]:
            with tempfile.TemporaryDirectory(prefix="strelitzia-private-") as tmp:
                d = Path(tmp)
                (d / "typing.md").write_bytes(data)
                for n, body in enumerate(tabs):
                    (d / f"note{n}.md").write_bytes(body)
                out = run.run(
                    "isolated copy · " + ("baseline" if index else "current"),
                    "xvfb-run",
                    "-a",
                    "-s",
                    "-screen 0 1440x1000x24 -noreset -nolisten tcp",
                    sys.executable,
                    "-B",
                    Path(__file__).resolve(),
                    programs[index],
                    d,
                    str(line),
                    "fixed" if fixed else "spread",
                    env=env,
                    capture=True,
                )
                row = json.loads(out.splitlines()[-1])
                if (
                    digest(programs[index]) != hashes[index]
                    or (d / "typing.md").read_bytes() != data
                    or any(
                        (d / f"note{n}.md").read_bytes() != body
                        for n, body in enumerate(tabs)
                    )
                ):
                    raise ValueError("Program or restored copy changed")
                row.update(
                    sha256=hashes[index], engine="baseline" if index else "current"
                )
                results.append(row)
    finally:
        copies.verify()
    report = {
        "unchanged": copies.checked,
        "cadence": "fixed" if fixed else "spread",
        "observations": results,
        "scope": "Xvfb software Vulkan. Input/scroll/tab dispatch to paint callback. Tab paint is separate.",
    }
    dest = RESULTS / ("vault-window-fixed.json" if fixed else "vault-window.json")
    save_report(dest, report)
    for d in results:
        print(
            d["engine"],
            "median µs",
            *(
                k + " " + str(statistics.median(d[k]))
                for k in ("input", "scroll", "tab_paint")
            ),
            "parsed bytes",
            d["work"].get("parsed_bytes", 0),
            "grids",
            sum(d["grids"]),
        )
    print(copies.checked, "files verified · target/lab/markdown/" + dest.name)


def exercise(exe, d, line, fixed):
    from desktop import Window, storage_profile, work_counts, x
    from md_tabs import resident

    def launch(files):
        # Do not reuse settings or recover a previous run in the tab pass.
        parent = Path(tempfile.mkdtemp(dir=d))
        profile = parent / storage_profile(exe)
        profile.mkdir()
        (profile / "settings.toml").write_text(
            'theme="dark"\nlanguage="zh-CN"\nwidth="focus"\nrestore_session=false\n',
            encoding="utf-8",
        )
        (parent / "cache").mkdir()
        return Window(exe, parent, files, parent / "cache")

    def keys(*args):
        x("key", "--delay", "29", *args)

    def response(log, kind):
        return [
            int(v)
            for v in re.findall(
                'editor response kind="?' + kind + r'"? delta_us=(\d+)', log
            )
        ]

    def copied():
        keys("ctrl+a", "ctrl+c")
        return signature(
            subprocess.check_output(
                ["xclip", "-selection", "clipboard", "-o"], timeout=3
            )
        )

    note = d / "typing.md"
    raw = note.read_bytes()
    lines = raw.splitlines(keepends=True)
    at = sum(map(len, lines[:line])) + len(lines[line].rstrip(b"\r\n"))
    win = launch([Path(f"{note}:{line + 1}")])
    try:
        window = win.focus()
        win.wait("editor ready")
        win.wait("Markdown update")
        x("mousemove", "--window", window, "535", "360")
        keys("End")
        time.sleep(0.16)
        win.sync()
        start = len(win.events)
        pss = resident(win.app.pid)
        # Spread short bursts across the X11 frame clock. Retain a fixed
        # cadence for comparing against the previous measurement method.
        delays = (28,) if fixed else (23, 35, 29, 19)
        for delay in delays:
            x("type", "--delay", str(delay), "x" * (COUNT // len(delays)))
        win.until(lambda: len(response(win.events[start:], "input")) >= COUNT)
        time.sleep(0.15)
        win.sync()
        typed = win.events[start:]
        if note.read_bytes() != raw:
            raise RuntimeError("Premature save")
        keys("ctrl+s")
        win.until(lambda: note.read_bytes() == raw[:at] + b"x" * COUNT + raw[at:])
        x("key", "--delay", "23", "--repeat", str(COUNT), "ctrl+z")
        time.sleep(0.11)
        keys("ctrl+s")
        win.until(lambda: note.read_bytes() == raw)
        start = len(win.events)
        delays = (32, 32) if fixed else (23, 37, 29, 43)
        for i, delay in enumerate(delays):
            x(
                "click",
                "--repeat",
                str(COUNT // len(delays)),
                "--delay",
                str(delay),
                "5" if i < len(delays) // 2 else "4",
            )
        win.until(lambda: len(response(win.events[start:], "scroll")) >= COUNT)
        time.sleep(0.1)
        win.sync()
        scroll = win.events[start:]
        if copied() != signature(raw):
            raise RuntimeError("Copy mismatch")
        report = {
            "input": response(typed, "input"),
            "scroll": response(scroll, "scroll"),
            "scroll_paint": [
                int(v)
                for v in re.findall(
                    r"viewport shaped=\d+(?: layout_us=\d+)? grids=\d+ paint_us=(\d+)", scroll
                )
            ],
            "work": work_counts(typed),
            "scroll_work": work_counts(scroll),
            "pss_input": pss,
            "pss_after": resident(win.app.pid),
        }
    finally:
        win.close()
    notes = [d / f"note{n}.md" for n in range(TAB_COUNT)]
    expected = {signature(p.read_bytes()) for p in notes}
    win = launch(notes)
    try:
        win.focus()
        win.until(lambda: win.events.count("buffer ready") >= TAB_COUNT)
        win.wait("editor ready")
        for _ in notes:
            keys("ctrl+Tab")
            time.sleep(0.105)
        win.sync()
        report.update(
            pss_tabs=resident(win.app.pid), tab_paint=[], tab=[], shaped=[], grids=[]
        )
        seen = set()
        for index in range(len(notes)):
            start = len(win.events)
            keys("ctrl+Tab")
            win.until(lambda offset=start: "viewport shaped=" in win.events[offset:])
            part = win.events[start:]
            match = re.search(r"viewport shaped=(\d+)(?: layout_us=\d+)? grids=(\d+) paint_us=(\d+)", part)
            if not match:
                raise RuntimeError("Missing tab paint")
            for key, v in zip(("shaped", "grids", "tab_paint"), match.groups()):
                report[key].append(int(v))
            report["tab"].extend(response(part, "tab"))
            seen.add(copied())
            keys("ctrl+Home")
            time.sleep(0.035 if fixed else (24 + 5 * (index % 5)) / 1000)
            win.sync()
        if seen != expected or len(seen) != TAB_COUNT:
            raise RuntimeError("Unexpected tab identity")
        if report["tab"] and len(report["tab"]) != TAB_COUNT:
            raise RuntimeError("Incomplete tab sample")
        if not fixed and report["tab"]:
            # Keep clipboard traffic and polling out of the timed sequence.
            # Three complete cycles should restore the starting document.
            first = copied()
            keys("ctrl+Home")
            time.sleep(0.1)
            win.sync()
            start = len(win.events)
            for n in range(TAB_COUNT * 3):
                x("key", "--delay", "4", "ctrl+Tab")
                time.sleep((30 + (13 * n % 19)) / 1000)
            win.until(
                lambda offset=start: (
                    len(response(win.events[offset:], "tab")) >= TAB_COUNT * 3
                )
            )
            log = win.events[start:]
            report["turns"] = response(log, "tab")
            report["turn_work"] = work_counts(log)
            report["turn_updates"] = log.count("Markdown update")
            report["turn_grids"] = sum(
                int(n) for n in re.findall(r"viewport shaped=\d+(?: layout_us=\d+)? grids=(\d+)", log)
            )
            if len(report["turns"]) != TAB_COUNT * 3 or copied() != first:
                raise RuntimeError("Unexpected tab after three cycles")
        report["evictions"] = win.events.count("projection evicted")
    finally:
        win.close()
    return report


if __name__ == "__main__":
    if len(sys.argv) != 5 or "xvfb-run" not in os.getenv("XAUTHORITY", ""):
        raise SystemExit("Requires the isolated local launcher")
    try:
        folder = Path(sys.argv[2]).resolve(strict=True)
        if folder.parent != Path(
            tempfile.gettempdir()
        ).resolve() or not folder.name.startswith("strelitzia-private-"):
            raise ValueError("Expected a temporary workspace")
        for name in ["typing.md", *(f"note{n}.md" for n in range(TAB_COUNT))]:
            source = folder / name
            if (
                source.is_symlink()
                or not source.is_file()
                or source.stat().st_nlink != 1
            ):
                raise ValueError("Expected ordinary copies")
        result = exercise(
            Path(sys.argv[1]), folder, int(sys.argv[3]), sys.argv[4] == "fixed"
        )
        print(json.dumps(result))
    except (
        RuntimeError,
        ValueError,
        OSError,
        subprocess.SubprocessError,
        IndexError,
    ) as exc:
        # Window diagnostics may contain a path. Never echo a raw exception.
        raise SystemExit("Private copy check failed: " + type(exc).__name__) from None
