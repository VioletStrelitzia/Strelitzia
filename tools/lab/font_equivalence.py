"""Compare the actual Linux shaping, layout and SVG consumers. Generated inputs only."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile

TEXT = (
    "# 小字与组合字符\n\n"
    "字形与位置　简体中文、繁體中文、日本語・かな、한글。第 7 章。\n\n"
    "A café and a cafe\u0301. A\u030a Å — ﬁ ffi office affinity AV To 123456.\n\n"
    "计划 12 · سلام بالعالم ١٢٣ · שלום עולם · version 7.1\n\n"
    "हिन्दी नमस्ते। বাংলা ভাষা ไทย ภาษาไทย กำลังทดสอบ\n\n"
    "Ω Σ Δ αβγ · naïve — ş Ș Ħ · Й и\u0306 · x\u0323\u0301\n\n"
    "👩🏽‍💻 🇨🇳 ✈️ 1️⃣ 👨‍👩‍👦 ❤️ · $P(x,y)$ 与 $\\sigma$。\n\n"
    "**不同字重，Bold text。**以及 *italic* 与 `0O lI 1 -> =>` 。\n\n"
    "换行前的连写和标点。The final word must not fit into the remaining "
    "space without shaping. العربية — again 中文，次行的开头应保持相同。\n"
)

DIAGRAMS = {
    "flow": "flowchart LR\nA[采样] --> B{一致吗}\nB -->|继续| C[测量 12]\nB --> A",
    "message": "sequenceDiagram\nAlice->>Bob: 记录 AV 123\nBob-->>Alice: 回复",
    "node": "flowchart TD\nA[office affinity] --> B[组合 café]\nB --> C[σ + αβ]",
}


def diagram(exe, text, dark, tile, env):
    result = subprocess.run(
        [exe, "--render-mermaid", *tile], input=bytes([dark]) + text.encode(),
        stdout=subprocess.PIPE, timeout=10, env=env, check=True,
    ).stdout
    w, h = struct.unpack("<II", result[-8:])
    if w * h * 4 + 8 != len(result) or not w * h:
        raise ValueError("Invalid diagram dimensions")
    if not tile and len(set(result[:-8:4])) < 8:
        raise ValueError("Empty diagram")
    return result


def diagrams(programs):
    results = []
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        env = dict(os.environ, HOME=folder, XDG_CACHE_HOME=folder)
        config = root / "fonts.conf"
        config.write_text(
            "<fontconfig><dir>/usr/share/fonts/opentype/noto</dir></fontconfig>",
            encoding="utf-8",
        )
        env["FONTCONFIG_FILE"] = str(config)
        for kind, text in DIAGRAMS.items():
            for dark in (False, True):
                for tile in ([], ["1032", "752", "108", "19", "600", "514"]):
                    a, b = (diagram(exe, text, dark, tile, env) for exe in programs)
                    results.append(dict(
                        kind=kind, dark=dark, tile=bool(tile),
                        size=struct.unpack("<II", b[-8:]),
                        sha256=hashlib.sha256(b).hexdigest(), identical=a == b,
                    ))
    return results


def screens(programs):
    if "xvfb-run" not in os.getenv("XAUTHORITY", "") or not os.getenv("DISPLAY"):
        raise ValueError("Use a private xvfb-run display")
    from PIL import ImageChops
    import md_visual

    result = []
    original = md_visual.SOURCE
    try:
        md_visual.SOURCE = TEXT
        for scale in (1, 1.25, 1.5, 2):
            a, b = (md_visual.images(p, scale, False) for p in programs)
            for mode, screen in b.items():
                raw = screen.tobytes()
                diff = ImageChops.difference(a[mode], screen)
                if len(set(raw)) < 15:
                    raise ValueError("Blank text sample")
                result.append(dict(
                    scale=scale, mode=mode, pixels=screen.width * screen.height,
                    sha256=hashlib.sha256(raw).hexdigest(),
                    identical=not diff.getbbox(), bounds=diff.getbbox(),
                ))
    finally:
        md_visual.SOURCE = original
    return result


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("programs", type=Path, nargs=2)
    cli.add_argument("--desktop", action="store_true")
    args = cli.parse_args()
    programs = [p.resolve(strict=True) for p in args.programs]
    report = screens(programs) if args.desktop else diagrams(programs)
    print(json.dumps(report))
    if not all(r["identical"] for r in report):
        raise SystemExit("Rendered samples differ")


if __name__ == "__main__":
    main()
