"""Synthetic pixel, caret, scrolling and round-trip contracts on a private X server."""

import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from desktop import Window, x
from PIL import Image, ImageChops

SOURCE = (
    "# 观测笔记\n\n**示例：均值可信度有多高？**这次先核对目录右边的注释。\n\n"
    "```text\n"
    "project/                                # 实验记录、参数、代码与笔记保存在同一目录，按编号核对清单。\n"
    "├── README.md                           # 阅读方法、样本来源和本次观察的版本。\n"
    "│   └── seed.toml                       # 种子的编号。\n"
    "└── angles.csv                          # 包含叶片序号、实测角度、理论角度与误差，末尾是本次记录的识别码。  STRELITZIA\n"
    "```\n\n**工作说明。**例如，下面这段代码有自己独立的横向位置。\n\n"
    "```python\nfrom pathlib import Path\n"
    'data = Path("samples/2027/01/observations/experimental/angles/golden-angle-comparison/light_direction.csv")\n'
    "print(data)\n```\n\n"
    "在点 $P(x,y)$ 的邻域内，用 $\\sigma$ 确定尺度。看 [[结果#样本|实验笔记]]。\n\n"
    "- [x] 调整尺度\n- [ ] 记录误差\n\n| 区域 | 测量值 |\n|---|---:|\n| **A** | 123 |\n"
)


def key(*keys):
    x("key", "--clearmodifiers", "--delay", "40", *keys)
    time.sleep(0.11)


def clipboard():
    key("ctrl+c")
    return subprocess.check_output(
        ["xclip", "-selection", "clipboard", "-o"], timeout=2
    )


def tracks(image):
    """First physical x for each horizontal scrollbar thumb in the dark theme."""
    colors = [bytes(c) * 14 for c in [(144, 143, 136), (151, 150, 143)]]
    candidates = {}
    raw = image.tobytes()
    for color in colors:
        p = 0
        while (at := raw.find(color, p)) >= 0:
            y, left = divmod(at // 3, image.width)
            if 105 < y < image.height - 22:
                candidates[y] = min(candidates.get(y, image.width), left)
            p = at + len(color)
    ys = sorted(candidates)
    groups = []
    while ys:
        group = [ys.pop(0)]
        while ys and ys[0] - group[-1] < 3:
            group.append(ys.pop(0))
        groups.append(
            (min(candidates[k] for k in group), round(sum(group) / len(group)))
        )
    return groups


def interact(first, take, handle, note, w):
    left, other = tracks(first)
    x(
        "mousemove",
        "--window",
        handle,
        str(left[0] + 25),
        str(left[1]),
        "mousedown",
        "1",
        "sleep",
        "0.06",
        "mousemove",
        "--window",
        handle,
        "1180",
        str(left[1]),
        "sleep",
        "0.11",
        "mouseup",
        "1",
    )
    moved = take("drag")
    a, b = tracks(moved)
    if a[0] <= left[0] + 50 or b != other:
        raise ValueError("A drag moved the wrong block")
    x(
        "keydown",
        "Shift_L",
        "mousemove",
        "--window",
        handle,
        "460",
        str(other[1] - 30),
        "click",
        "--repeat",
        "7",
        "--delay",
        "20",
        "5",
        "keyup",
        "Shift_L",
    )
    aa, bb = tracks(take("wheel"))
    if aa != a or bb[0] <= b[0]:
        raise ValueError("Horizontal wheel changed more than its own block")
    x(
        "mousemove",
        "--window",
        handle,
        str(left[0] + 836),
        str(left[1] - 20),
        "click",
        "--repeat",
        "2",
        "--delay",
        "68",
        "1",
    )
    if clipboard() != b"STRELITZIA":
        raise ValueError("End-of-line hit missed")
    key("ctrl+a")
    if clipboard() != SOURCE.encode():
        raise ValueError("Copy lost markup")
    key("ctrl+Home", "ctrl+shift+e")
    x("mousemove", "--window", handle, "303", "213", "click", "1")
    key("q")
    if note.read_bytes() != SOURCE.encode():
        raise ValueError("Edit bypassed manual saving")
    key("ctrl+s")
    w.until(lambda: b"q" in note.read_bytes())
    updated = note.read_text("utf-8")
    if updated.replace("q", "") != SOURCE or "q" not in updated.split("**")[1]:
        raise ValueError("Hit in bold text did not map to the expected span")
    key("ctrl+z", "ctrl+s")
    w.until(lambda: note.read_bytes() == SOURCE.encode())
    key("ctrl+Home", "ctrl+shift+e")


def images(exe, scale, run_actions, keep=None):
    with tempfile.TemporaryDirectory(prefix="strelitzia-geometry-") as root:
        d = Path(root)
        profile = subprocess.check_output(
            [exe, "--profile-name"], text=True, timeout=3
        ).strip()
        if profile not in ("violet", "violet-md-native"):
            raise ValueError("Wrong profile")
        (d / profile).mkdir()
        (d / profile / "settings.toml").write_text(
            'theme="dark"\nlanguage="zh-CN"\nwidth="focus"\nsource_wrap=true\n',
            encoding="utf8",
        )
        note = d / "观察记录.md"
        note.write_bytes(SOURCE.encode())
        (d / "cache").mkdir()
        w = Window(exe, d, [note], d / "cache", scale=scale)
        try:
            wid = w.focus()
            w.wait("editor ready")
            width, height = round(1260 * scale), round(900 * scale)
            x("windowmove", wid, "0", "0", "windowsize", wid, str(width), str(height))
            time.sleep(0.15)
            key("ctrl+b", "ctrl+shift+e")
            x("mousemove", "--window", wid, "35", "34")

            def take(tag):
                time.sleep(0.23)
                w.sync()
                data = subprocess.check_output(
                    ["import", "-window", wid, "-depth", "8", "rgb:-"], timeout=8
                )
                if len(data) != width * height * 3:
                    raise ValueError("Unexpected pixel dimensions")
                im = Image.frombytes("RGB", (width, height), data)
                if keep:
                    keep.mkdir(parents=True, exist_ok=True)
                    im.save(keep / f"{profile}-{scale}-{tag}.png")
                return im

            reading = take("reading")
            if run_actions:
                interact(reading, take, wid, note, w)
            x("mousemove", "--window", wid, "35", "34")
            key("ctrl+shift+e", "ctrl+Home", "shift+End")
            live = take("live")
            key("ctrl+e", "ctrl+Home", "shift+End")
            source = take("source")
            key("ctrl+a")
            if clipboard() != SOURCE.encode() or note.read_bytes() != SOURCE.encode():
                raise ValueError("Source changed")
            area = (
                round(18 * scale),
                round(104 * scale),
                width - round(18 * scale),
                height - round(30 * scale),
            )
            return {
                name: img.crop(area)
                for name, img in [
                    ("reading", reading),
                    ("live", live),
                    ("source", source),
                ]
            }
        finally:
            w.close()


def cursor_walk(exe):
    """Exercise logical byte movement through GPUI, the clipboard and persistence."""
    if "xvfb-run" not in os.environ.get("XAUTHORITY", ""):
        raise ValueError("Use an isolated Xvfb display")
    with tempfile.TemporaryDirectory(prefix="strelitzia-graphemes-") as tmp:
        d = Path(tmp)
        profile = subprocess.check_output(
            [exe, "--profile-name"], text=True, timeout=3
        ).strip()
        if profile not in ("violet", "violet-md-native"):
            raise ValueError("Unexpected profile")
        (d / profile).mkdir()
        (d / "cache").mkdir()
        (d / profile / "settings.toml").write_text(
            'theme="dark"\nlanguage="zh-CN"\nrestore_session=false\n'
        )
        file = d / "text.md"
        atoms = ["中", "👩🏻‍🔬", "e\u0301", "🇨🇳", "क्षि", "𠀀\U000e0100", "각"]
        body = "".join(atoms) + "\r\n中文_word42 结束\r\n"
        file.write_bytes(body.encode())
        w = Window(exe, d, [file], d / "cache")
        try:
            w.focus()
            w.wait("editor ready")
            key("ctrl+Home")
            for atom in atoms:
                key("shift+Right")
                if clipboard() != atom.encode():
                    raise ValueError("An extended grapheme was split during selection")
                key("Right")
            key("ctrl+Home", "Right", "Delete")
            if file.read_bytes() != body.encode():
                raise ValueError("Delete bypassed manual saving")
            key("ctrl+s")
            w.until(lambda: file.read_bytes() == body.replace(atoms[1], "", 1).encode())
            key("ctrl+z", "ctrl+s")
            w.until(lambda: file.read_bytes() == body.encode())
            key("ctrl+Home", "Right", "Right", "BackSpace", "ctrl+s")
            w.until(lambda: file.read_bytes() == body.replace(atoms[1], "", 1).encode())
            key("ctrl+z", "ctrl+s")
            w.until(lambda: file.read_bytes() == body.encode())
            key("ctrl+Home", "Down", "Home", "ctrl+shift+Right")
            if clipboard() != "中文_word42".encode():
                raise ValueError("Word navigation lost a mixed identifier")
            return len(atoms)
        finally:
            w.close()


def check(executables, keep=None):
    if not os.getenv("DISPLAY") or "xvfb-run" not in os.environ.get("XAUTHORITY", ""):
        raise ValueError("Use an isolated Xvfb display")
    for path in executables:
        cursor_walk(path)
    results = []
    for scale in (1, 1.25, 1.5, 2):
        pairs = [images(path, scale, scale == 1, keep) for path in executables]
        for name, picture in pairs[0].items():
            raw = picture.tobytes()
            if len(set(raw)) < 15:
                raise ValueError("Blank viewport")
            differences = 0
            for other in pairs[1:]:
                differences += int(
                    ImageChops.difference(other[name], picture).getbbox() is not None
                )
            results.append(
                {
                    "scale": scale,
                    "mode": name,
                    "pixels": picture.width * picture.height,
                    "sha256": hashlib.sha256(raw).hexdigest(),
                    "mismatches": differences,
                }
            )
        if len({r["sha256"] for r in results[-3:]}) != 3:
            raise ValueError("Modes did not switch")
    return results


if __name__ == "__main__":
    paths = [Path(p).resolve(strict=True) for p in sys.argv[1:]]
    if not paths:
        raise SystemExit("Specify at least one native program")
    keep = (
        Path(os.environ["STRELITZIA_PIXEL_DIR"])
        if os.getenv("STRELITZIA_PIXEL_DIR")
        else None
    )
    report = check(paths, keep)
    print(json.dumps(report))
    if any(r["mismatches"] for r in report):
        raise SystemExit(1)
