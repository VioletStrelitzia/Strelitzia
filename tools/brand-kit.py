"""Export the editable Strelitzia artwork and native UI examples without build caches."""

import argparse
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["workspace"]["package"]["version"]
NAME = f"Strelitzia-{VERSION}-brand"


def artwork():
    art = ROOT / "assets/brand"
    doc = ROOT / "docs/brand"
    assets = {
        "LICENSE": ROOT / "LICENSE",
        "logo/Strelitzia.ico": ROOT / "assets/violet.ico",
        "logo/Strelitzia-desktop.svg": ROOT / "assets/violet.svg",
        "logo/Strelitzia-desktop.png": art / "strelitzia.png",
        "concepts/comparison.svg": doc / "concepts.svg",
        "concepts/comparison.png": doc / "concepts.png",
    }
    for name in ("strelitzia", "strelitzia-small", "strelitzia-wordmark", "strelitzia-symbolic"):
        assets[f"logo/{name}.svg"] = art / f"{name}.svg"
    for path in sorted((art / "concepts").glob("*.svg")):
        assets[f"concepts/{path.name}"] = path
    for name in ("writing", "table", "remote", "source"):
        assets[f"design/{name}.svg"] = doc / f"{name}.svg"
    for name in (
        "desktop", "home", "code", "search", "filenames", "tabs", "tree", "trace", "connect",
        "examples", "cell", "split", "save", "windows-home", "windows-picker", "windows-filenames",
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
    data["README.txt"] = f"""Strelitzia {VERSION} · 鹤望兰
AI 时代的轻量级个人编辑工作站
A lightweight personal editing workstation for the AI era.

选定图形为 E 飞鹤。logo 里有透明底 SVG、16–24px 简化版、单色版、横向组合和桌面图标。
横向字标使用 Georgia 或系统衬线字体。单色 SVG 跟随 currentColor。
主色为 #D97757、#8C5945 和 #7886AD。themes 目录是内置的深浅两套主题定义。
concepts 包含六版原稿和对比图。design 是四张可编辑布局稿，screenshots 是原生窗口截图。
截图中 windows- 开头的图片来自独立的 Wine 环境，其余为 Linux 原生窗口。
本版新增 filenames.png 和 windows-filenames.png，其余界面沿用 0.2.2 示例。
示例中的连接地址、轨迹和观测数据均为演示内容。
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
