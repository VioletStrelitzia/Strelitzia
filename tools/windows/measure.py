"""Wine-only interaction check for the same synthetic trajectories used by Linux."""

import hashlib
import json
import os
import re
import selectors
import shutil
import subprocess
import tempfile
import time
import zipfile
from pathlib import Path

from package import ROOT, STEM
from process_log import finish


def digest(path):
    with path.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest()


def x(*args):
    return subprocess.check_output(["xdotool", *args], text=True, timeout=5).strip()


def sample(wine, exe, label, folder, name, count, repeat):
    begin = time.monotonic_ns()
    proc = subprocess.Popen(
        [wine, exe, "C:\\TraceBench\\" + name],
        cwd=folder,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    markers = {}
    log = bytearray()
    needle = f"trajectory viewport rows={count} event=".encode()

    def elapsed():
        return round((time.monotonic_ns() - begin) / 1e6, 3)

    with selectors.DefaultSelector() as sel:
        sel.register(proc.stdout, selectors.EVENT_READ)

        def read(n, timeout):
            end = time.monotonic() + timeout
            while time.monotonic() < end:
                if sel.select(0.1):
                    block = os.read(proc.stdout.fileno(), 65536)
                    if not block:
                        break
                    log.extend(block)
                    if b"previewed trajectory prefix" in log and "preview_ms" not in markers:
                        markers["preview_ms"] = elapsed()
                    plain = re.sub(rb"\x1b\[[\d;]*m", b"", log)
                    if needle + str(n).encode() + b"\n" in plain.replace(b"\r\n", b"\n"):
                        return
            raise RuntimeError(f"Missing {n} in {name} under {label}: {log[-360:]}")

        try:
            read(1, 25)
            markers["ready_ms"] = elapsed()
            read_match = re.search(rb"file load finished elapsed_us=(\d+)", log)
            if read_match:
                markers["read_us"] = int(read_match[1])
            time.sleep(0.35)
            win = x("search", "--onlyvisible", "--name", "^Violet$").splitlines()[0]
            x("windowfocus", "--sync", win)
            begin = time.monotonic_ns()
            x("key", "--delay", "1", "ctrl+End")
            read(count, 10)
            markers["end_ms"] = elapsed()
            row = {"round": repeat, "build": label, "name": name, "events": count, **markers}
            close_started = time.monotonic_ns()
            x("key", "alt+F4")
            # The measured application must exit cleanly. Wine helpers may
            # hold the pipe open even after its own final output is flushed.
            status = finish(proc, sel, log, 15)
            row["close_ms"] = round((time.monotonic_ns() - close_started) / 1e6, 3)
            if status or b"panicked" in log:
                print("Incomplete sample", json.dumps(row), flush=True)
                panic = log.find(b"panicked")
                detail = log[max(0, panic - 160):panic + 1600] if panic >= 0 else log[-1000:]
                raise RuntimeError(
                    f"Exit failure in {label}:{name} round {repeat}, "
                    f"status={status}, panic={panic >= 0}: "
                    + detail.decode("utf-8", errors="replace")
                )
            return row
        finally:
            if proc.poll() is None:
                proc.kill()
                proc.wait()
            proc.stdout.close()


def measure(directory, root, wine, server, exercise):
    assert __debug__ and Path(os.environ["WINEPREFIX"]) == root / "wine"
    rounds = int(os.environ.get("VIOLET_WINE_ROUNDS", "6"))
    assert 1 <= rounds <= 24
    data = {
        "runtime": "Wine / Xvfb / software graphics, private prefix",
        "images": {},
        "inputs": {},
        "samples": [],
    }
    flags = {
        "cwd": root,
        "timeout": 100,
        "stdin": subprocess.DEVNULL,
        "stdout": subprocess.DEVNULL,
    }
    subprocess.run([server, "-p240"], check=True, **flags)
    subprocess.run([wine, "wineboot.exe", "-i"], check=True, **flags)
    drive = root / "wine/drive_c"
    (drive / "Violet 示例").mkdir()
    folder = drive / "TraceBench"
    folder.mkdir()
    binaries = {}
    for build, source in (
        ("baseline", ROOT / "dist/Violet-0.1.2-windows-x64.zip"),
        ("full", directory / (STEM + ".zip")),
        ("lite", directory / (STEM + "-lite.zip")),
    ):
        sums = source.with_name(source.stem + "-SHA256SUMS.txt").read_text("ascii")
        assert f"{digest(source)}  {source.name}\n" in sums
        dst = drive / (build + ".exe")
        with (
            zipfile.ZipFile(source) as bundle,
            bundle.open("Violet/Violet.exe") as app,
            dst.open("xb") as f,
        ):
            shutil.copyfileobj(app, f)
        binaries[build] = dst
        data["images"][build] = {"sha256": digest(dst), "bytes": dst.stat().st_size}
    mod = directory / (STEM + "-lite-trajectory.vmod")
    shutil.copyfile(mod, drive / "trajectory.vmod")
    subprocess.run(
        [wine, binaries["lite"], "--install-module", "trajectory", r"C:\trajectory.vmod"],
        check=True,
        **flags,
    )
    data["module"] = {"bytes": mod.stat().st_size, "sha256": digest(mod)}
    gen = 'import {traceFixtures} from "./benchmarks/trace-view.mjs"; console.log(JSON.stringify(traceFixtures(process.argv[1],true)))'
    tasks = json.loads(
        subprocess.check_output(["node", "--input-type=module", "-e", gen, folder], cwd=ROOT)
    )
    for name, n, per in tasks:
        f = folder / name
        data["inputs"][name] = {"sha256": digest(f), "bytes": f.stat().st_size, "events": n * per}
    labels = list(binaries)
    for repeat in range(rounds + 1):
        order = labels[repeat % 3 :] + labels[: repeat % 3]
        if repeat % 2:
            order.reverse()
        for name, n, per in tasks:
            for build in order:
                try:
                    row = sample(wine, binaries[build], build, folder, name, n * per, repeat)
                    assert digest(folder / name) == data["inputs"][name]["sha256"]
                except Exception as error:
                    data["incomplete"] = {
                        "round": repeat, "build": build, "name": name,
                        "verified": digest(folder / name) == data["inputs"][name]["sha256"],
                        "reason": type(error).__name__,
                    }
                    directory = tempfile.mkdtemp(prefix="windows-traces-", dir=ROOT / "target/qa")
                    report = Path(directory) / "partial.json"
                    report.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
                    print("Partial report", report, flush=True)
                    raise
                data["samples"].append(row)
                print(repeat, build, name, row["ready_ms"], row["end_ms"], flush=True)
    # This is a second disposable copy. Exercise actual save and rollback
    # on the exact input that crossed the ordinary-file paging cutoff.
    original = (folder / "large-history.jsonl").read_bytes()
    old = "本次读数为 24999。".encode()
    assert original.count(old) == 1
    expected = original.replace(old, b"x")
    for build in ("full", "lite"):
        exercise(
            wine,
            binaries[build],
            drive,
            "合成历史.jsonl",
            original,
            ["ctrl+End", "Return", "ctrl+a", "x", "ctrl+Return"],
            expected,
            "rows=100000 event=100000",
            "rows=100000 event=1",
        )
    data["last_event_save_undo"] = ["full", "lite"]
    report = Path(tempfile.mkdtemp(prefix="windows-traces-", dir=ROOT / "target/qa")) / "report.json"
    report.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
    print("Report", report)
