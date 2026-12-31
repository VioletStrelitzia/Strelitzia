"""Export the editable Strelitzia artwork and native UI examples without build caches."""

import argparse
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
import tempfile

from release_id import ROOT, STEM

NAME = STEM + "-brand"


def artwork():
    art = ROOT / "assets/brand"
    doc = ROOT / "docs/brand"
    assets = {
        "LICENSE": ROOT / "LICENSE",
        "logo/Strelitzia.ico": ROOT / "assets/violet.ico",
        "logo/Strelitzia-desktop.svg": ROOT / "assets/violet.svg",
        "logo/Strelitzia-desktop.png": art / "strelitzia.png",
        "ui/controls.svg": art / "controls.svg",
        "ui/StrelitziaSymbols.ttf": art / "StrelitziaSymbols.ttf",
        "design/identity.md": doc / "identity.md",
        "design/anatomy.svg": doc / "anatomy.svg",
        "design/anatomy.png": doc / "anatomy.png",
        "design/flight-angles.png": doc / "flight-angles.png",
        "design/dual-marks.png": doc / "dual-marks.png",
        "design/f-plus.svg": doc / "f-plus.svg",
        "design/f-plus.png": doc / "f-plus.png",
        "design/controls.png": doc / "controls.png",
        "concepts/comparison.svg": doc / "concepts.svg",
        "concepts/comparison.png": doc / "concepts.png",
    }
    for name in ("strelitzia", "strelitzia-small", "strelitzia-wordmark", "strelitzia-symbolic"):
        assets[f"logo/{name}.svg"] = art / f"{name}.svg"
    for variant in ("papercut", "papercut-white", "b3-papercut", "b3-papercut-white"):
        name = f"strelitzia-{variant}.svg"
        assets[f"logo/{name}"] = art / name
    for name in ("dual-marks.svg", "paper-crane.svg", "paper-crane.png", "feather-studies.png",
                 "k1-studies.png", "beak-studies.png", "cover.png", "cover.svg"):
        assets[f"design/{name}"] = doc / name
    for variant in ("dark", "light", "ink", "ivory", "symbolic", "wordmark-dark", "wordmark-light"):
        name = f"strelitzia-b3-{variant}.svg"
        assets[f"logo/{name}"] = art / name
    for path in sorted((art / "concepts").glob("*.svg")):
        assets[f"concepts/{path.name}"] = path
    for name in ("writing", "table", "remote", "source"):
        assets[f"design/{name}.svg"] = doc / f"{name}.svg"
    for name in (
        "dual-marks-dark", "dual-marks-light",
        "f-plus-home", "f-plus-editor", "f-plus-commands", "f-plus-about", "windows-f-plus-home",
        "reader-screen", "reader-screen-en", "code-screen", "code-screen-en", "pdf-screen", "pdf-screen-en",
        "0.2.7-ui-flow", "0.2.7-ui-flow-en",
        "0.2.6-ui-grid", "0.2.6-ui-grid-en", "0.2.6-ui-run", "0.2.6-ui-run-en",
        "0.2.6-ui-book", "0.2.6-ui-book-en", "0.2.6-ui-pdf", "0.2.6-ui-pdf-en",
    ):
        assets[f"screenshots/{name}.png"] = doc / f"{name}.png"
    for name in ("dark", "light"):
        assets[f"themes/graphite-{name}.toml"] = ROOT / f"assets/themes/graphite-{name}.toml"
    return assets


def export(folder):
    folder.mkdir(exist_ok=True, parents=True)
    assets = artwork()
    data = {k: v.read_bytes() for k, v in assets.items()}
    assert sum(k.startswith("concepts/") and k.endswith(".svg") for k in data) == 7
    data["README.txt"] = f"""{STEM} · 鹤望兰
AI 时代的轻量级个人编辑工作站
A lightweight personal editing workstation for the AI era.

设计记录与拆解图 · Design notes and diagrams — design/identity.md
K1-A 飞鹤与 B3+ 简标共用，见 design/dual-marks.png。纯文本简写为小写 y/。
K1-A 用于桌面、首页、关于和常规标题栏。紧凑标题栏使用 B3+，橙色三瓣为羽翼，蓝色斜线为躯干和鸟首。
Use K1-A on the desktop and welcome screen, B3+ in compact headers and y/ in plain text.
For B3+, dark and light indicate the background. Ink and ivory are monochrome. The symbolic SVG uses currentColor.
K1-A 剪纸飞鹤 · Silhouette — logo/strelitzia-papercut.svg / strelitzia-papercut-white.svg
B3+ 轻羽剪影 · Silhouette — logo/strelitzia-b3-papercut.svg / strelitzia-b3-papercut-white.svg
logo 里有透明底 SVG、16–24px 简化版、单色版、横向组合和桌面图标。
横向字标优先使用本机的 Anthropic Serif Web，缺少时按应用的衬线字体顺序回退。
字标保留可编辑文字，单色 SVG 跟随 currentColor。包内不附带正文和品牌文字字体。
ui/controls.svg 是 24 单位网格上的 108 个功能图标。StrelitziaSymbols.ttf 为程序内嵌图标字体。
themes 包含两套内置主题。design 还包含四张可编辑工作区布局稿。
0.2.7-ui-flow 展示 PDF 连续阅读。The 0.2.7 screenshots show continuous PDF scrolling in both themes.
screenshots 目录中的 0.2.6-ui 系列展示工作表选区、语言模块与运行输出、电子书评论和 PDF 批注。文件名以 -en 结尾的是英文版。
The eight 0.2.6-ui screenshots show real Linux windows. Use the -en files for the English interface.
reader、code 和 pdf 系列来自 0.2.5，f-plus 系列来自 0.2.4。windows- 开头的图片来自 Wine，其余来自 Linux。
concepts 中的 A–F 和对比图是 0.2.1 的初稿，旧稿 F 与这次的 F+ 分属两轮选稿。
""".encode("utf-8-sig")
    data["SHA256SUMS.txt"] = "".join(
        f"{sha256(data[k]).hexdigest()}  {k}\n" for k in sorted(data)
    ).encode()
    with tempfile.TemporaryDirectory(dir=folder) as d:
        path = Path(d) / (NAME + ".zip")
        with ZipFile(path, "x") as bundle:
            for name, payload in sorted(data.items()):
                info = ZipInfo(f"{NAME}/{name}")
                info.external_attr = 0o100644 << 16
                bundle.writestr(info, payload, compress_type=ZIP_DEFLATED, compresslevel=9)
        with ZipFile(path) as bundle:
            if len(bundle.infolist()) != len(data) or any(
                bundle.read(f"{NAME}/{name}") != payload for name, payload in data.items()
            ):
                raise ValueError("Brand kit readback failed")
        dest = folder / path.name
        if dest.exists():
            raise FileExistsError(dest)
        path.rename(dest)
        print(f"Verified {len(data)} brand files in {dest.name}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    export(parser.parse_args().out)
