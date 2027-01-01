"""Stage only the approved release files and verify the package before publication."""
import json
import os
import shutil
import struct
import subprocess
import tempfile
import sys
import zipfile
from collections import defaultdict
from hashlib import sha256
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from release_id import ROOT, VERSION, STEM as PACKAGE_STEM

STEM = PACKAGE_STEM + "-windows-x64"
SAMPLES = ["typography.md", "data/observations.csv", "data/stations.json", "data/report.toml",
           "data/pipeline.yaml", "code/measure.py", "example/Workspace.mmd",
           "example/Spiral/Golden-angle.epub", "example/Spiral/Golden-angle-en.epub",
           "example/Spiral/Spiral-study.pdf", "example/Spiral/Angles.xlsx"]


def verify_exe(binary):
    data = binary.read_bytes()
    pe, = struct.unpack_from("<I", data, 60)
    header = pe + 24
    if (data[:2] != b"MZ" or data[pe:pe+6] != b"PE\0\0\x64\x86" or
            struct.unpack_from("<H", data, header)[0] != 0x20b or
            struct.unpack_from("<H", data, header+68)[0] != 2):
        raise ValueError("Expected a 64-bit Windows GUI executable")
    if struct.unpack_from("<II", data, pe+12) != (0, 0):
        raise ValueError("Unexpected COFF symbols in release file")
    for family in ("VioletSansSC-Regular.otf", "VioletUISC-Regular.otf"):
        if data.count((ROOT / "assets/fonts" / family).read_bytes()) != 1:
            raise ValueError(f"Expected one embedded copy of {family}")
    if b"PerMonitorV2" not in data:
        raise ValueError("Missing DPI manifest")
    # Identical vertex programs may share one linked copy. Resolve every
    # requested stage against the actual bytecode instead of counting tags.
    override = os.environ.get("GPUI_SHADERS_DIR")
    shader_dirs = [Path(override)] if override else (
        path.parent for path in (binary.parent / "build").rglob("opaque_quad_vs.cso"))
    for directory in shader_dirs:
        shaders = list(directory.glob("*.cso"))
        if len(shaders) == 16 and all(f.stat().st_size and f.read_bytes() in data for f in shaders):
            break
    else:
        raise ValueError("Missing D3D11 shader bytecode")
    for path in (ROOT, Path.home()):
        if len(str(path)) > 5 and os.fsencode(path) in data:
            raise ValueError("Local build path in release file")


def dependencies(target, engine="reference"):
    features=["--no-default-features","--features",f"violet-app/full,violet-app/md-{engine}"]
    meta = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--offline", "--format-version=1",
         "--filter-platform",target,*features], cwd=ROOT))
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n["deps"] for n in meta["resolve"]["nodes"]}
    pending = [p["id"] for p in packages.values() if p["name"] == "violet-app"]
    selected = set()
    while pending:
        key = pending.pop()
        if key not in selected:
            selected.add(key)
            pending.extend(d["pkg"] for d in nodes[key]
                           if any(k["kind"] is None for k in d["dep_kinds"]))
    return sorted((packages[k] for k in selected if packages[k]["source"]),
                  key=lambda p: (p["name"], p["version"]))


def notices(target,engine="reference"):
    text = ["Strelitzia · Third-party notices", "",
            "Strelitzia uses local changes to GPUI, Ropey and Tree-sitter. The release can include",
            "offline trajectory and SSH extensions built from the same workspace.",
            "Language modules call tools installed by the user. No toolchains are bundled.", ""]
    if "windows" in target:
        text += ["The Windows and Direct3D backends include local changes to font selection,",
                 "window creation, optional touchpad support and graphics compatibility.", ""]
    else:
        text += ["The Linux build includes local font, shaping, rendering and scheduling changes.",
                 "Patched dependencies are described in the accompanying build instructions.", ""]
    # Deduplicate license bodies across releases of the same crate.
    bodies = defaultdict(list)
    for pkg in dependencies(target,engine):
        name = pkg["name"]
        label = f"{name} {pkg['version']}"
        text.append(f"{label}    {pkg['license'] or 'see license file'}    {pkg['repository'] or ''}")
        root = Path(pkg["manifest_path"]).parent
        files = {p for p in root.iterdir() if p.is_file() and
                 p.name.lower().startswith(("license", "licence", "notice", "copying", "copyright"))}
        if pkg["license_file"]:
            files.add(root / pkg["license_file"])
        if name == "ratex-katex-fonts":
            files.add(root / "fonts/OFL.txt")
        if name == "zstd-sys":
            files.add(root / "zstd/LICENSE")
        for file in sorted(files):
            message = file.read_text(encoding="utf-8-sig", errors="replace").strip()
            if message and label not in bodies[message]:
                bodies[message].append(label)
        if name == "winapi":
            bodies[(root / "LICENSE-MIT").read_text(encoding="utf-8").strip()].append("winapi-x86_64-pc-windows-gnu")
    if engine=="native":
        tables=ROOT/"crates/violet-markdown-native/tables"
        for item in ("README.md","PYTHON-LICENSE.txt","UNICODE-LICENSE.txt"):
            text.extend(["",(tables/item).read_text(encoding="utf-8")])
    text.extend(["", (HERE / "extra-licenses.txt").read_text(encoding="utf-8")])
    rust = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    for filename in ["MIT.txt", "Apache-2.0.txt", "GCC-exception-3.1.txt", "GPL-3.0-or-later.txt"]:
        path = rust / "share/doc/rust/licenses" / filename
        if path.is_file():
            bodies[path.read_text(encoding="utf-8").strip()].append("Rust toolchain / " + filename)
    if target.endswith("-windows-gnu"):
        for name in ("mingw-w64-common", "gcc-mingw-w64-base", "nsis"):
            compiler = shutil.which("x86_64-w64-mingw32-gcc")
            if compiler:
                path = Path(compiler).parent.parent / "share/doc" / name / "copyright"
                if path.is_file():
                    bodies[path.read_text(encoding="utf-8", errors="replace").strip()].append(name)
    for body, owners in bodies.items():
        text.extend(["", "-" * 76, ", ".join(owners), "", body])
    return "\n".join(text)


def windows_text(path, content):
    path.write_text(content, encoding="utf-8-sig", newline="\r\n")


def stage(binary, target, folder):
    verify_exe(binary)
    folder.mkdir()
    shutil.copyfile(binary, folder / "Violet.exe")
    shutil.copyfile(ROOT / "assets/fonts/OFL.txt", folder / "Fonts-OFL.txt")
    shutil.copyfile(ROOT / "LICENSE", folder / "LICENSE.txt")
    windows_text(folder / "README.txt", (HERE / "README.txt").read_text(encoding="utf-8"))
    windows_text(folder / "ThirdPartyNotices.txt", notices(target))
    examples = folder / "Examples"
    examples.mkdir()
    for relative in SAMPLES:
        source = ROOT / "docs" / relative
        shutil.copyfile(source, examples / source.name)
    messages = [
        {"role": "user", "content": "请统计观测表里有几个站点。"},
        {"role": "assistant", "content": "我会根据站点名称去重。"},
        {"role": "tool", "content": "北岸、湖心、山顶"},
        {"role": "assistant", "content": "共 3 个站点，分别是北岸、湖心和山顶。"},
    ]
    (examples / "conversation.jsonl").write_text(
        "".join(json.dumps(r, ensure_ascii=False) + "\n" for r in messages),
        encoding="utf-8", newline="\r\n")


def sign(path, certificate, timestamp_url):
    if not certificate:
        return
    if len(certificate)!=40 or any(c not in "0123456789abcdefABCDEF" for c in certificate):
        raise ValueError("Expected a certificate thumbprint")
    args = ["signtool", "sign", "/fd", "SHA256", "/sha1", certificate]
    if timestamp_url:
        args.extend(["/tr", timestamp_url, "/td", "SHA256"])
    subprocess.run([*args, path], check=True)
    subprocess.run(["signtool", "verify", "/pa", path], check=True)


def publish(binary, target, out, module_dir=None, certificate=None, timestamp_url=None):
    stem = STEM + ("-lite" if module_dir else "")
    out.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        tmp = Path(tmp)
        folder = tmp / "Strelitzia"
        stage(binary, target, folder)
        sign(folder/"Violet.exe", certificate, timestamp_url)
        archive, setup = tmp / (stem + ".zip"), tmp / (stem + "-setup.exe")
        modules = []
        if module_dir:
            for kind in ("trajectory", "ssh"):
                module = tmp / (stem + "-" + kind + ".vmod")
                shutil.copyfile(module_dir / (kind + ".vmod"), module)
                modules.append(module)
        with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
            for path in sorted(folder.rglob("*")):
                if path.is_file():
                    z.write(path, path.relative_to(tmp))
        with zipfile.ZipFile(archive) as z:
            if z.testzip() or z.read("Strelitzia/Violet.exe") != (folder/"Violet.exe").read_bytes():
                raise ValueError("ZIP verification failed")
        size = sum(f.stat().st_size for f in folder.iterdir() if f.is_file())
        prefix = "/" if os.name == "nt" else "-"
        defines = {"VERSION": VERSION, "OUTPUT": setup, "SOURCE": folder, "SIZE_KIB": (size+1023)//1024}
        subprocess.run(["makensis", prefix+"V2", prefix+"INPUTCHARSET", "UTF8",
                        *(f"{prefix}D{k}={v}" for k, v in defines.items()), "setup.nsi"],
                       check=True, cwd=HERE)
        sign(setup, certificate, timestamp_url)
        if setup.read_bytes()[:2] != b"MZ":
            raise ValueError("Invalid installer")
        sums = tmp / (stem + "-SHA256SUMS.txt")
        sums.write_text("".join(f"{sha256(p.read_bytes()).hexdigest()}  {p.name}\n"
                                for p in (archive, setup, *modules)), encoding="ascii", newline="\n")
        for file in (archive, setup, *modules, sums):
            file.replace(out / file.name)
            print(out / file.name)
