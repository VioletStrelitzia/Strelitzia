"""One Poppler micro-experiment. All pixel buffers are transient and all inputs are read-only."""

import argparse
import json
import shutil
import subprocess
import tempfile
import time
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SAMPLE = ROOT / "docs/example/Spiral/Spiral-study.pdf"


def document():
    """Two gray pages, one 8-bit image and an antialiased path. All offsets are computed."""
    rgb = bytes(range(256)) * 256

    def stream(data, description=""):
        return f"<< /Length {len(data)} {description} >>\nstream\n".encode() + data + b"\nendstream"

    objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>",
        b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 480 580] /Resources << /XObject << /I 5 0 R >> >> /Contents 6 0 R >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 480 580] /Resources << >> /Contents 7 0 R >>",
        stream(
            zlib.compress(rgb),
            "/Type /XObject /Subtype /Image /Width 256 /Height 256 "
            "/BitsPerComponent 8 /ColorSpace /DeviceGray /Filter /FlateDecode",
        ),
        stream(b"q 480 0 0 580 0 0 cm /I Do Q"),
        stream(b"0.1 g 28 56 m 88 375 l 452 585 l 210 260 l h f"),
    ]
    buf = bytearray(b"%PDF-1.4\n")
    offsets = []
    for i, obj in enumerate(objects, 1):
        offsets.append(len(buf))
        buf.extend(f"{i} 0 obj\n".encode() + obj + b"\nendobj\n")
    start = len(buf)
    n = len(objects) + 1
    buf.extend(f"xref\n0 {n}\n0000000000 65535 f \n".encode())
    for offset in offsets:
        buf.extend(f"{offset:010d} 00000 n \n".encode())
    buf.extend(f"trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n".encode())
    return bytes(buf)


def frame(pipe):
    if pipe.readline(64) != b"P6\n":
        raise ValueError("Expected P6")
    w, h = map(int, pipe.readline(64).split())
    if not 0 < w <= 2048 or not 0 < h <= 2048 or pipe.readline(64) != b"255\n":
        raise ValueError("Invalid raster dimensions")
    data = pipe.read(3 * w * h)
    if len(data) != 3 * w * h:
        raise ValueError("Truncated page")
    return w, h, data


def read(tool, path, n, batch=False, crop=None):
    args = [
        "timeout",
        "-k",
        "1",
        "6",
        "prlimit",
        "--as=2147483648",
        "--cpu=5",
        "--",
        tool,
        "-q",
        "-f",
        str(n),
        "-l",
        str(n + int(batch)),
    ]
    if not batch:
        args.append("-singlefile")
    if crop is not None:
        args.extend(
            ["-scale-dimension-before-rotation", "-scale-to-x", "994", "-scale-to-y", "1200"]
        )
        if crop >= 0:
            for key, value in zip(
                ("-x", "-y", "-W", "-H"), (210 - crop, 280 - crop, 128 + 2 * crop, 128 + 2 * crop)
            ):
                args.extend((key, str(value)))
    else:
        args.extend(("-scale-to", "1200"))
    start = time.perf_counter_ns()
    with subprocess.Popen(
        [*args, path], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL
    ) as proc:
        first = frame(proc.stdout)
        t = (time.perf_counter_ns() - start) / 1e6
        second = frame(proc.stdout) if batch else None
        if proc.stdout.read(1) or proc.wait() != 0:
            raise ValueError("Unexpected renderer output")
    return first, second, t


def crop_test(tool):
    w, h, full = read(tool, SAMPLE, 1, crop=-1)[0]
    if (w, h) != (994, 1200):
        raise ValueError("Unexpected sample dimensions")
    counts = {}
    for guard in (0, 4, 16, 64):
        width, height, tile = read(tool, SAMPLE, 1, crop=guard)[0]
        if width != height or width != 128 + 2 * guard:
            raise ValueError("Cropped result is the wrong size")
        diff = 0
        for row in range(128):
            a = ((280 + row) * w + 210) * 3
            b = ((guard + row) * width + guard) * 3
            diff += sum(x != y for x, y in zip(full[a : a + 384], tile[b : b + 384], strict=True))
        counts[guard] = diff
    return counts


def pair_test(tool, path, page):
    reference = None
    times = []
    for batch in (False, True, True, False):
        start = time.perf_counter_ns()
        a, b, head = read(tool, path, page, batch)
        if not batch:
            b = read(tool, path, page + 1)[0]
        total = (time.perf_counter_ns() - start) / 1e6
        if reference is not None and (a, b) != reference:
            raise ValueError("Sequential and separate output do not match")
        reference = (a, b)
        times.append({"batch": batch, "first_ms": round(head, 2), "total_ms": round(total, 2)})
    sizes = []
    for w, h, data in reference:
        gray = data[::3] == data[1::3] == data[2::3]
        sizes.append(
            {
                "width": w,
                "height": h,
                "bgra": w * h * 4,
                "exact_gray": gray,
                "compact": w * h * (1 if gray else 4),
            }
        )
    return {"pages": sizes, "observations": times, "equal": True}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sample", type=Path)
    parser.add_argument("--page", type=int, default=1)
    parser.add_argument("--poppler", default=shutil.which("pdftoppm"))
    args = parser.parse_args()
    if not args.poppler or not 1 <= args.page < 1_000_000:
        parser.error("Expected pdftoppm and a positive page with a successor")
    with tempfile.TemporaryDirectory() as tmp:
        if args.sample:
            path = args.sample.resolve(strict=True)
        else:
            path = Path(tmp) / "synthetic.pdf"
            path.write_bytes(document())
        summary = pair_test(args.poppler, path, args.page)
        if not args.sample:
            summary["spiral_crop_rgb_differences"] = crop_test(args.poppler)
        print(json.dumps(summary))


if __name__ == "__main__":
    main()
