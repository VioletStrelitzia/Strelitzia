"""Compare generated raster previews and check uploads on an isolated Linux desktop."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import tempfile
import time

from PIL import Image, ImageOps

import md_latency
from desktop import Window, storage_profile, work_counts, x

SAMPLES = [
    ("L", "png", 2048),
    ("RGB", "png", 2048),
    ("RGB", "jpg", 1536),
    ("L", "jpg", 1536),
    ("LA", "png", 1536),
    ("RGBA", "webp", 1536),
]


def generate(pic, mode, fmt, edge):
    ramp = Image.frombytes("L", (edge, edge), bytes(range(256)) * (edge**2 // 256))
    vertical = ramp.transpose(Image.Transpose.TRANSPOSE)
    channels = {
        "RGB": (vertical, ramp, ImageOps.invert(ramp)),
        "LA": (ramp, vertical),
        "RGBA": (vertical, ramp, ramp, vertical),
    }
    img = ramp if mode == "L" else Image.merge(mode, channels[mode])
    img.save(pic, **({"progressive": True} if fmt == "jpg" else {}))


def displayed(win):
    last = None
    for _ in range(24):
        time.sleep(0.16)
        win.sync()
        raw = bytearray(md_latency.grab((412, 184, 460, 405)))
        del raw[3::4]
        if last == raw and len(set(raw[1::3])) > 60:
            return raw
        last = raw
    raise ValueError("No stable gradient in synthetic crop")


def window(exe, folder, pic, driver, index, copy, shared_cache):
    root = folder / f"client{index}"
    root.mkdir()
    settings = root / storage_profile(exe)
    settings.mkdir()
    (settings / "settings.toml").write_text(
        'theme="dark"\nlanguage="zh-CN"\nwidth="focus"\nrestore_session=false\n',
        encoding="utf-8",
    )
    cache = shared_cache or folder / "cache"
    cache.mkdir(exist_ok=True)
    win = Window(exe, root, [pic], cache, driver=driver, copy_uploads=copy)
    try:
        handle = win.focus()
        win.wait("viewport shaped=")
        x("windowmove", handle, "0", "0", "windowsize", handle, "1280", "860")
        x("key", "ctrl+b")
        x("mousemove", "--window", handle, "38", "40")
        before = displayed(win)
        proc = Path("/proc", str(win.app.pid))
        smaps = (proc / "smaps_rollup").read_text()
        status = (proc / "status").read_text()
        expected = "libvulkan_intel.so" if driver else "libvulkan_lvp.so"
        if expected not in (proc / "maps").read_text():
            raise RuntimeError("Requested Vulkan driver not found")
        if driver and not any(os.readlink(p).startswith("/dev/dri/renderD")
                              for p in (proc / "fd").iterdir() if p.is_symlink()):
            raise RuntimeError("Missing Intel render device")
        offset = len(win.events)
        start = work_counts(win.events)
        x("key", "ctrl+alt+t")
        win.until(lambda: "viewport shaped=" in win.events[offset:])
        after = displayed(win)
        end = work_counts(win.events[offset:])
        return (before, after), {
            "pss_kib": int(re.search(r"^Pss:\s+(\d+)", smaps, re.M)[1]),
            "hwm_kib": int(re.search(r"^VmHWM:\s+(\d+)", status, re.M)[1]),
            "queued": {k: v for k, v in start.items() if k.startswith("atlas_")},
            "theme": {k: v for k, v in end.items() if k.startswith("atlas_")},
        }
    finally:
        win.close()


def compare(apps, driver, uploads, shared_cache=None):
    for index, (mode, fmt, edge) in enumerate(SAMPLES):
        with tempfile.TemporaryDirectory() as d:
            folder = Path(d)
            pic = folder / ("sample." + fmt)
            generate(pic, mode, fmt, edge)
            digest = hashlib.sha256(pic.read_bytes()).digest()
            order = [0, 1] if index % 2 == 0 else [1, 0]
            if shared_cache:
                order.reverse()
                if not index:
                    # Prime the driver once. Both arms then see the same cache.
                    window(apps[0], folder, pic, driver, 2, False, shared_cache)
            pair = {}
            for i in order:
                pair[i] = window(apps[i], folder, pic, driver, i, uploads and i == 0, shared_cache)
            if hashlib.sha256(pic.read_bytes()).digest() != digest:
                raise ValueError("Source image changed")
            (reference, a), (actual, b) = pair[0], pair[1]
            diff = [sum(x != y for x, y in zip(left, right, strict=True))
                    for left, right in zip(reference, actual, strict=True)]
            expected = edge**2 * (1 if mode == "L" else 4)
            yield dict(mode=mode, format=fmt, edge=edge, order="BA" if order[0] else "AB",
                       arms=[a, b], differences=diff,
                       sha256=[hashlib.sha256(crop).hexdigest() for crop in actual])
            if any(diff):
                raise ValueError("Preview pixels differ")
            if uploads and a["queued"].get("atlas_copied", 0) < expected:
                raise ValueError("Missing control copy")
            if b["queued"].get("atlas_shared", 0) < expected or (
                b["queued"]["atlas_shared"] != b["queued"].get("atlas_flushed")
            ):
                raise ValueError("Expected a complete shared upload")
            if b["theme"].get("atlas_shared", 0) >= expected:
                raise ValueError("A palette change reuploaded the same raster")


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("programs", type=Path, nargs=2)
    cli.add_argument("--intel", action="store_true")
    cli.add_argument("--uploads", action="store_true",
                     help="Force a queue copy in program A. Supply the same executable twice.")
    cli.add_argument("--warm", action="store_true",
                     help="Prime a shared driver cache and reverse the arm order")
    args = cli.parse_args()
    if "xvfb-run" not in os.getenv("XAUTHORITY", "") or not os.getenv("DISPLAY"):
        cli.error("Use a private xvfb-run desktop")
    apps = [p.resolve(strict=True) for p in args.programs]
    if args.uploads and not apps[0].samefile(apps[1]):
        cli.error("--uploads requires the same program in both arms")
    intel = Path("/usr/share/vulkan/icd.d/intel_icd.json")
    md_latency.init()
    try:
        with tempfile.TemporaryDirectory() as tmp:
            cache = Path(tmp) if args.warm else None
            for result in compare(apps, intel if args.intel else None, args.uploads, cache):
                print(json.dumps(result), flush=True)
    finally:
        md_latency.close(md_latency.conn)


if __name__ == "__main__":
    main()
