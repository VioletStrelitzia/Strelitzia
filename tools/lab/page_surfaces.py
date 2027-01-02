"""Same-binary GPUI BGRA and R8 display contracts on an isolated X11 server."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile
import time

import md_latency
from desktop import ROOT, Window, accesses, storage_profile, work_counts, x

sys.path.insert(0, str(ROOT / "benchmarks"))
from pdf_pages import surface_fixture


def displays(exe, driver, bgra, scale, *, copy=False):
    width, height = 1248, 884
    with tempfile.TemporaryDirectory(prefix="strelitzia-pages-") as tmp:
        d = Path(tmp)
        profile = d / storage_profile(exe)
        profile.mkdir()
        (profile / "settings.toml").write_text(
            'theme="dark"\nlanguage="zh-CN"\npdf_continuous=true\nrestore_session=false\n',
            encoding="utf-8",
        )
        book = d / "paper.pdf"
        book.write_bytes(surface_fixture())
        (d / "cache").mkdir()
        win = Window(exe, d, [book], d / "cache", scale, bgra=bgra, driver=driver, copy_uploads=copy)
        frames = {}

        def take(key):
            # Only compare final RGB pixels in the synthetic reader. No
            # menus, captions or cursor blinking, and no screenshots on disk.
            time.sleep(0.20)
            win.sync()
            rect = (228, 177, 820, 530)
            pixels = bytearray(md_latency.grab(rect))
            del pixels[3::4]
            frames[key] = pixels

        def visit(number, down):
            start = len(win.events)
            x("key", "ctrl+alt+Page_Down" if down else "ctrl+alt+Page_Up")
            win.until(lambda: any(t[1] == number and t[4] for t in accesses(win.events[start:])))

        try:
            handle = win.focus()
            x("windowmove", handle, "0", "0", "windowsize", handle, str(width), str(height))
            win.wait("PDF page ready")
            win.wait("PDF neighbor")
            x("key", "ctrl+b")
            x("mousemove", "--window", handle, "40", "40")
            take("gradient")
            mark = len(win.events)
            x("key", "--delay", "35", *(["ctrl+alt+equal"] * 3))
            win.wait("tile ready", mark)
            take("detail")
            x("key", "ctrl+alt+0")
            time.sleep(0.1)
            visit(2, True)
            win.until(lambda: any(t[1] == 3 for t in accesses(win.events)))
            take("vector")
            visit(3, True)
            take("color")
            visit(2, False)
            take("revisit")
            counts = work_counts(win.events)
            maps = Path(f"/proc/{win.app.pid}/maps").read_text()
            if driver is not None:
                if "libvulkan_intel.so" not in maps:
                    raise RuntimeError("Hardware route did not use the requested Vulkan ICD")
                if not any(os.readlink(p).startswith("/dev/dri/renderD")
                           for p in Path(f"/proc/{win.app.pid}/fd").iterdir() if p.is_symlink()):
                    raise RuntimeError("No active render device")
            elif "libvulkan_lvp.so" not in maps:
                raise RuntimeError("Software Vulkan ICD not observed")
            assert counts.get("page_upload_bytes", 0) > 0
            assert counts.get("detail_bytes", 0) > 0
            for field in ("page_gray_bytes", "detail_gray_bytes"):
                assert bool(counts.get(field)) == (not bgra), (field, counts)
            assert len(set(frames["gradient"][1::3])) >= 100
            assert len(set(frames["vector"][1::3])) > 2
            assert any(r > g + 50 for r, g in zip(frames["color"][2::3], frames["color"][1::3]))
            return frames, counts
        finally:
            win.close()


def compare(exe, driver, scale, uploads=False):
    reference, before = displays(exe, driver, not uploads, scale, copy=uploads)
    actual, after = displays(exe, driver, False, scale)
    if uploads:
        if before.get("atlas_shared", 0) or before.get("atlas_copied", 0) < before["page_upload_bytes"]:
            raise ValueError("Control did not copy the visible pages")
        if after.get("atlas_shared", 0) < after["page_gray_bytes"]:
            raise ValueError("Gray page bypassed the shared queue")
        if after["atlas_shared"] != after.get("atlas_flushed", 0):
            raise ValueError("Synthetic upload did not reach the queue")
    results = {}
    for key, old in reference.items():
        new = actual[key]
        differences = [abs(a - b) for a, b in zip(old, new, strict=True) if a != b]
        results[key] = {
            "pixels": len(old) // 3,
            "changed_channels": len(differences),
            "largest_delta": max(differences, default=0),
            "hash": hashlib.sha256(new).hexdigest(),
        }
    print(json.dumps(dict(driver="intel" if driver else "lvp", scale=scale,
                          before=before, after=after, images=results)), flush=True)
    if any(r["changed_channels"] for r in results.values()):
        raise ValueError("Visible RGB pixels differ")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--intel", action="store_true")
    parser.add_argument("--scale", choices=(1.0, 1.25, 1.5), type=float, default=1.)
    parser.add_argument("--uploads", action="store_true",
                        help="Keep Gray8 on and compare owned versus shared uploads")
    args = parser.parse_args()
    if "xvfb-run" not in os.getenv("XAUTHORITY", "") or not os.getenv("DISPLAY"):
        parser.error("Use a private Xvfb server")
    intel = Path("/usr/share/vulkan/icd.d/intel_icd.json")
    if args.intel and not intel.is_file():
        parser.error("Unavailable Intel Vulkan ICD")
    md_latency.init()
    try:
        compare(args.exe.resolve(strict=True), intel if args.intel else None, args.scale, args.uploads)
    finally:
        md_latency.close(md_latency.conn)


if __name__ == "__main__":
    main()
