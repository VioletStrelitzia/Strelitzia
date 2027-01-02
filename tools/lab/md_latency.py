"""Opt-in Xvfb observer. Synthetic fixture, XTest and 550×63 outside-client pixel samples.
A single binary toggles the scheduling experiment. Never read the user's desktop.
"""

import ctypes as C
import hashlib
import json
import os
import re
import statistics as st
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

from desktop import storage_profile, x
from frame_samples import stages, summary

mono = time.monotonic_ns


class Img(C.Structure):
    _fields_ = [
        ("width", C.c_int),
        ("height", C.c_int),
        ("offset", C.c_int),
        ("format", C.c_int),
        ("data", C.c_void_p),
        ("order", C.c_int),
        ("unit", C.c_int),
        ("bo", C.c_int),
        ("pad", C.c_int),
        ("depth", C.c_int),
        ("stride", C.c_int),
        ("bpp", C.c_int),
    ]


def init():
    global grab, fake, move, conn, close
    L = C.CDLL("libX11.so.6")
    T = C.CDLL("libXtst.so.6")
    P = C.c_void_p
    N = C.c_int
    U = C.c_ulong
    V = C.c_uint

    def fn(l, f, res, *args):
        v = getattr(l, f)
        v.argtypes = list(args)
        v.restype = res
        return v

    conn = fn(L, "XOpenDisplay", P, C.c_char_p)(None)
    assert conn
    read = fn(L, "XGetImage", C.POINTER(Img), P, U, N, N, V, V, U, N)
    drop = fn(L, "XDestroyImage", N, C.POINTER(Img))
    close = fn(L, "XCloseDisplay", N, P)
    root = fn(L, "XDefaultRootWindow", U, P)(conn)
    key = fn(T, "XTestFakeKeyEvent", N, P, V, N, U)
    button = fn(T, "XTestFakeButtonEvent", N, P, V, N, U)
    code = fn(L, "XKeysymToKeycode", C.c_ubyte, P, U)(conn, ord("m"))
    assert code
    xy = fn(T, "XTestFakeMotionEvent", N, P, N, N, N, U)
    flush = fn(L, "XFlush", N, P)

    def fake(b, down):
        if b:
            keycode = button(conn, b, int(down), 0)
        else:
            keycode = key(conn, code, int(down), 0)
        assert keycode
        flush(conn)

    def move(xx, yy):
        xy(conn, 0, xx, yy, 0)
        flush(conn)

    def grab(rect):
        ptr = read(conn, root, *rect, U(-1), 2)
        if not ptr:
            raise RuntimeError("no capture")
        try:
            p = ptr.contents
            assert p.bpp == 32 and p.stride == rect[2] * 4
            return C.string_at(p.data, p.height * p.stride)
        finally:
            drop(ptr)


def phase(sample, rect, before):
    from PIL import Image, ImageChops

    # Score the largest stable change from start to end, not a cursor blink.
    shape = rect[2:]
    pic = lambda buf: Image.frombytes("RGB", shape, buf, "raw", "BGRX")
    a = pic(before)
    b = pic(sample[-1][1])

    def count(img):
        return sum(ImageChops.difference(img, b).getchannel(1).histogram()[38:])

    changed = count(a)
    if changed < 80:
        return None
    return next(t for t, raw in sample if count(pic(raw)) <= changed * 0.15)


def pulse(read, app, count=16):
    # Hold real wheel cadence above the GPUI input-rate threshold. Count
    # renders separately from retained scene submissions after the burst.
    offset = len(read())
    for _ in range(count):
        fake(5, True)
        fake(5, False)
        time.sleep(0.008)
    end = time.time_ns() // 1000
    time.sleep(1.12)
    if app.poll() is not None:
        raise RuntimeError("Trial stopped")
    log = read()[offset:]
    n = len(re.findall(r'editor response kind="?scroll', log))
    if n != count:
        raise ValueError(f"Missing burst inputs: {n} / {count}")

    def tail(kind):
        return sum(
            end + 100_000 <= int(t) < end + 1_100_000
            for t in re.findall(r"violet-frame " + kind + r" us=(\d+)", log)
        )

    return {
        "wheel": n,
        "draws": log.count("violet-frame draw "),
        "submits": log.count("violet-frame submit "),
        "after_draws": tail("draw"),
        "after_submits": tail("submit"),
    }


def sample(rect, kind, hold, clock, wl):
    before = grab(rect)
    off = (time.time_ns() - mono()) // 1000
    co = (time.clock_gettime_ns(clock) - mono()) // 1000
    start = mono()
    fake(kind, True)
    release = 0
    samples = []
    last = before
    gaps = []
    tm = start
    while mono() - start < (87000000 if wl else 58500000):
        if not release and mono() - start >= hold * 1000000:
            release = mono()
            fake(kind, False)
        pix = grab(rect)
        now = mono()
        gaps.append((now - tm) // 1000)
        tm = now
        if pix != last:
            samples.append((now, pix))
            last = pix
        time.sleep(0.00065)
    if not release:
        release = mono()
        fake(kind, False)
    seen = phase(samples, rect, before) if samples else None
    return {
        "clock": start // 1000 + co,
        "stop": time.time_ns() // 1000,
        "kind": "scroll" if kind else "input",
        "wall": (start // 1000) + off,
        "hold": hold * 1000,
        "release": (release - start) // 1000,
        "visible": None if seen is None else (seen - start) // 1000,
        "poll": st.median(gaps),
        "gap": max(gaps),
    }


def until(fn):
    end = mono() + 7_000_000_000
    while mono() < end:
        try:
            if value := fn():
                return value
        except sp.CalledProcessError:
            pass
        time.sleep(0.015)
    raise TimeoutError("Private test window not ready")


def measure(exe, platform, enabled, limit, hardware):
    wl = platform == "wayland"
    with tempfile.TemporaryDirectory(prefix="strelitzia-latency-") as tmp:
        d = Path(tmp)
        env = {
            k: v
            for k, v in os.environ.items()
            if not k.startswith(("VIOLET_", "GPUI_", "STRELITZIA_"))
        }
        env.update(
            {
                k: tmp
                for k in (
                    "HOME",
                    "XDG_DATA_HOME",
                    "XDG_CONFIG_HOME",
                    "XDG_STATE_HOME",
                    "XDG_RUNTIME_DIR",
                )
            }
        )
        env.update(
            XDG_CACHE_HOME=str(d / "cache"),
            VIOLET_TRACE="1",
            VIOLET_WORK_EVENTS="1",
            VIOLET_INTERACTION_TRACE="1",
            LIBGL_ALWAYS_SOFTWARE="1",
            XMODIFIERS="@im=none",
            XDG_SESSION_TYPE=platform,
        )
        if hardware and not wl:
            raise ValueError(
                "Use --platform wayland for a Vulkan client on isolated Weston"
            )
        env["VIOLET_PACE"] = str(int(enabled))
        icd = next(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"), None)
        if icd:
            env["VK_DRIVER_FILES"] = str(icd)
        for k in ("WAYLAND_DISPLAY", "SSH_AUTH_SOCK", "SSH_ASKPASS", "XDG_CONFIG_DIRS"):
            env.pop(k, None)
        env["DBUS_SESSION_BUS_ADDRESS"] = "unix:path=/strelitzia-lab-no-service"
        desk = None
        if wl:
            desk = sp.Popen(
                [
                    "weston",
                    "--backend=x11",
                    "--renderer=gl" if hardware else "--renderer=pixman",
                    "--idle-time=0",
                    "--socket=lab0",
                    "--no-config",
                    "--shell=kiosk-shell.so",
                    "--width=1280",
                    "--height=860",
                    "--log=" + str(d / "desk.log"),
                ],
                env=env,
                stdout=sp.DEVNULL,
                stderr=sp.DEVNULL,
            )
            until(lambda: (d / "lab0").exists())
            env.pop("DISPLAY")
            if hardware:
                env.pop("VK_DRIVER_FILES", None)
                env.pop("LIBGL_ALWAYS_SOFTWARE", None)
            env["WAYLAND_DISPLAY"] = "lab0"
        profile = storage_profile(exe)
        (d / profile).mkdir()
        (d / profile / "settings.toml").write_text(
            'language="zh-CN"\ntheme="dark"\nwidth="focus"\nrestore_session=false\n'
        )
        note = d / "copy.md"
        initial = "ABCDEF · 原位编辑 **数据** 和 $P(x,y)$。\n\n" + "".join(
            f"第 {n} 行  —  {'文本' * (n % 5 + 1)} {n * n}  **问？**正文等测试文字。\n\n"
            for n in range(500)
        )
        note.write_text(initial, encoding="utf8")
        trace = d / "trace"
        app = sp.Popen(
            [exe, note], cwd=d, env=env, stderr=sp.STDOUT, stdout=trace.open("wb")
        )

        def read():
            return re.sub(r"\x1b\[[\d;]*m", "", trace.read_text(errors="replace"))

        try:
            until(lambda: "editor ready" in read())
            wid = until(
                lambda: (
                    next(
                        (
                            id
                            for id in x(
                                "search", "--onlyvisible", "--name", ".*"
                            ).splitlines()
                            if "1280x860" in x("getwindowgeometry", id)
                        ),
                        None,
                    )
                    if wl
                    else x(
                        "search", "--onlyvisible", "--pid", str(app.pid)
                    ).splitlines()[0]
                )
            )
            x("windowfocus", wid)
            params = {
                k: int(v)
                for k, v in re.findall(
                    r"(\w+)=(\d+)", x("getwindowgeometry", "--shell", wid)
                )
                if k in ["X", "Y", "WIDTH", "HEIGHT"]
            }
            x0 = params["X"]
            y0 = params["Y"]
            move(x0 + 620, y0 + 448)
            time.sleep(0.6)
            if wl:
                x("click", "1")
                time.sleep(0.05)
                x("key", "ctrl+Home")
                time.sleep(0.1)

            stamp = re.search(r"violet-present clock=(\d+)", read())
            clock = int(stamp[1]) if stamp else time.CLOCK_MONOTONIC
            if clock not in {
                time.CLOCK_MONOTONIC,
                time.CLOCK_MONOTONIC_RAW,
                time.CLOCK_REALTIME,
                time.CLOCK_BOOTTIME,
            }:
                raise ValueError("Unknown presentation clock")
            events = []
            for i in range(limit * 2):
                kind = 0 if i < limit else 5 if i % limit < limit // 2 else 4
                hold = (1, 4, 8, 12, 18, 25)[i % 6] if not kind else 1
                # Content only. Snapshot the virtual screen outside the application.
                rect = (x0 + 329, y0 + (118 if not kind else 165), 550, 63)
                time.sleep(0.003 + ((i * 11) % 17) / 1000)

                events.append(sample(rect, kind, hold, clock, wl))
            time.sleep(0.11)
            log = read()
            software = bool(
                re.search(
                    r"Selected GPU adapter: [^\n]*(lavapipe|llvmpipe)",
                    log,
                    re.IGNORECASE,
                )
            )
            if hardware and (software or "Selected GPU adapter:" not in log):
                raise RuntimeError("No hardware adapter selected")
            rows = stages(log, events)
            burst = pulse(read, app)
            x("key", "ctrl+s")
            until(lambda: note.read_bytes() == ("m" * limit + initial).encode())
            return {
                "paced": enabled,
                "display": platform,
                "hardware": not software,
                "intel": bool(
                    re.search(r"Selected GPU adapter: [^\n]*Intel", log, re.IGNORECASE)
                ),
                "period_ns": sorted(
                    {
                        int(r)
                        for r in re.findall(
                            r"violet-present timestamp=\d+ refresh=(\d+)", log
                        )
                    }
                ),
                "rows": rows,
                "burst": burst,
                "summary": summary(rows),
            }
        finally:
            for child in (app, desk):
                if child and child.poll() == None:
                    child.terminate()
                    try:
                        child.wait(3)
                    except sp.TimeoutExpired:
                        child.kill()
                        child.wait()


def main():
    import argparse

    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("binary", type=Path)
    cli.add_argument("--platform", choices=("x11", "wayland", "both"), default="x11")
    cli.add_argument("--events", type=int, choices=[6, 12, 18, 24], default=12)
    cli.add_argument(
        "--system-gpu",
        action="store_true",
        help="Use the system adapter for the Wayland client, leaving Weston isolated",
    )
    cli.add_argument("--reverse", action="store_true")
    cli.add_argument("--output", type=Path)
    args = cli.parse_args()
    if not sys.platform.startswith("linux") or "xvfb-run" not in os.environ.get(
        "XAUTHORITY", ""
    ):
        cli.error("Use an isolated xvfb-run session")
    exe = args.binary.resolve(strict=True)
    if sp.check_output([exe, "--markdown-engine"], timeout=4).strip() != b"native":
        cli.error("Expected a native build")
    displays = ["x11", "wayland"] if args.platform == "both" else [args.platform]
    planned = [(p, e) for p in displays for e in [False, True]]
    if args.reverse:
        planned.reverse()
    report = {
        "unit": "us",
        "sha256": hashlib.sha256(exe.read_bytes()).hexdigest(),
        "series": [],
    }
    init()
    try:
        for p, e in planned:
            record = measure(exe, p, e, args.events, args.system_gpu)
            if p == "x11" and e and not any(row["early"] for row in record["rows"]):
                raise RuntimeError("No paced input. Use the tuned Linux host.")
            print(p, "paced" if e else "control", record["burst"], flush=True)
            for kind, data in record["summary"].items():
                print(
                    kind,
                    data["visible_count"],
                    "of",
                    data["events"],
                    {
                        k: v[1]
                        for k, v in data.items()
                        if type(v) is list and k not in ("gap", "gpu_encode", "swap")
                    },
                    flush=True,
                )
            report["series"].append(record)
    finally:
        close(conn)
    target = args.output or Path(__file__).resolve().parents[
        2
    ] / "target/lab/markdown" / (
        "latency-reverse.json" if args.reverse else "latency.json"
    )
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(
        json.dumps(report, ensure_ascii=True, indent=2) + "\n", encoding="ascii"
    )
    if any(row["visible"] is None for case in report["series"] for row in case["rows"]):
        raise ValueError("Incomplete outside-client observations")


if __name__ == "__main__":
    main()
