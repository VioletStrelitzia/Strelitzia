"""Run sh tools/smoke windows after packaging. Only a new private Wine prefix is used."""
from hashlib import sha256
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
from time import monotonic, sleep
from zipfile import ZipFile

from package import ROOT, SAMPLES, STEM


def check_zip(folder, dest):
    archive = folder / (STEM + ".zip")
    setup = folder / (STEM + "-setup.exe")
    checksums = "".join(f"{sha256(p.read_bytes()).hexdigest()}  {p.name}\n"
                        for p in (archive, setup))
    assert checksums == (folder / (STEM + "-SHA256SUMS.txt")).read_text("ascii")
    files = ["Violet.exe", "README.txt", "Fonts-OFL.txt", "ThirdPartyNotices.txt", "LICENSE.txt"]
    examples = [Path(p).name for p in SAMPLES] + ["conversation.jsonl"]
    members = ["Violet/" + p for p in files] + ["Violet/Examples/" + p for p in examples]
    with ZipFile(archive) as bundle:
        assert sorted(bundle.namelist()) == sorted(members) and bundle.testzip() is None
        bundle.extractall(dest)
    return setup, files


def wait_until(predicate, message):
    deadline = monotonic() + 15
    while not predicate():
        if monotonic() > deadline:
            raise RuntimeError(message)
        sleep(.08)


def exercise(wine, binary, drive, name, data, keys, edited, expect=None, ready=None, readonly=False):
    doc = drive / "Violet 示例" / name
    doc.write_bytes(data)
    log = drive / "app.log"

    def x(*args):
        return subprocess.check_output(["xdotool", *args], text=True, timeout=5).strip()

    def key(chord):
        x("key", "--clearmodifiers", chord)
        sleep(.25)

    def trace():
        return log.read_text("utf-8", errors="replace")

    with log.open("wb") as out:
        app = subprocess.Popen([wine, binary, "C:\\Violet 示例\\" + name], cwd=drive,
                               stdout=out, stderr=subprocess.STDOUT)
        try:
            wait_until(lambda: app.poll() is not None or "window drawn" in trace(),
                       f"Window did not draw for {name}")
            assert app.poll() is None, trace()[-800:]
            sleep(.8)
            window = x("search", "--onlyvisible", "--name", "^Violet$").splitlines()[0]
            x("windowfocus", "--sync", window)
            if ready:
                wait_until(lambda: ready in trace(), f"Missing {ready} in {name}")
            for chord in keys:
                key(chord)
            if expect:
                wait_until(lambda: expect in trace(), f"Missing {expect} in {name}")
            if readonly:
                assert "editor ready" not in trace(), f"Unexpectedly editable: {name}"
            if edited is not None:
                assert doc.read_bytes() == data, f"Unexpected write before Ctrl+S in {name}"
                key("ctrl+s")
                wait_until(lambda: doc.read_bytes() == edited, f"Save failed for {name}")
                key("ctrl+z")
                key("ctrl+s")
                wait_until(lambda: doc.read_bytes() == data, f"Undo failed for {name}")
            key("alt+F4")
            result = app.wait(timeout=12)
            output = trace()
            if result or "panicked" in output:
                panic = output.find("panicked")
                details = output[max(0, panic-160):panic+2400] if panic >= 0 else output[-1800:]
                raise AssertionError(f"Exit {result} for {name}\n{details}")
            assert doc.read_bytes() == data
        finally:
            if app.poll() is None:
                app.kill()
                app.wait()
    print(f"PASS {name} ({len(data)} bytes)", flush=True)


def exercise_long_trace(wine, binary, drive):
    # Cross the ordinary large-document threshold. Edit the final structured
    # message while keeping the BOM, CRLF, escapes and every other byte intact.
    question = '{"role":"user","content":"点 $P(x,y)$ 的坐标是什么？"}\r\n'.encode()
    answer = ('{"role":"assistant","content":"' + '横坐标为 x，纵坐标为 y。' * 12 + '"}\r\n').encode()
    tail = b'{"role":"assistant","content":"last","meta":"\\u0061"}\r\n'
    data = b"\xef\xbb\xbf" + (question + answer) * 49_999 + question + tail
    assert len(data) > 20 * 1024 * 1024
    exercise(wine, binary, drive, "长轨迹.jsonl", data,
             ["ctrl+End", "Return", "ctrl+a", "x", "ctrl+Return"],
             data.replace(b'"last"', b'"x"'), "rows=100000 event=100000", "rows=100000 event=1")


def test_packages(folder, root, wine, server):
    setup, files = check_zip(folder, root)
    portable = root / "Violet"
    drive = root / "wine/drive_c"
    quiet = dict(cwd=root, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, timeout=90)
    # Start the private server first. Running wineboot first can leave the
    # default server alive and prevent us from setting its lifetime.
    subprocess.run([server, "-p90"], check=True, **quiet)
    subprocess.run([wine, "wineboot.exe", "-i"], check=True, **quiet)
    (drive / "Violet 示例").mkdir()
    text = (portable / "Examples/typography.md").read_text("utf-8").replace("\n", "\r\n").encode()
    bom = b"\xef\xbb\xbf"
    exercise(wine, portable / "Violet.exe", drive, "坐标.md", bom + text,
             ["ctrl+shift+e", "ctrl+shift+e", "ctrl+e", "ctrl+Home", "x"], bom + b"x" + text)
    subprocess.run([wine, setup, "/S"], check=True, **quiet)
    binary, = (drive / "users").glob("*/AppData/Local/Programs/Violet/Violet.exe")
    installed = binary.parent
    note = installed / "keep.txt"
    note.write_bytes(b"unrelated")
    subprocess.run([wine, setup, "/S"], check=True, **quiet)
    for name in files:
        assert (installed / name).read_bytes() == (portable / name).read_bytes()
    csv = "city,value\r\n北京,3\r\n上海,5\r\n".encode()
    exercise(wine, binary, drive, "采样 站点.csv", csv, ["Down", "Return", "x", "Return"],
             csv.replace("北京".encode(), b"x"))
    source = (portable / "Examples/measure.py").read_bytes()
    exercise(wine, binary, drive, "示例.py", source, ["ctrl+Home", "z"], b"z" + source)
    # One malformed scalar or NUL outside the viewport must protect the
    # whole original, including when a second read block is needed.
    for name, bad_byte in [("损坏.txt", b"\xff"), ("二进制.txt", b"\0")]:
        damaged = b"Station 000001\r\n" * 4096 + bad_byte + b"end"
        exercise(wine, binary, drive, name, damaged, ["ctrl+Home", "x", "ctrl+s"], None,
                 ready="first document paint", readonly=True)
    for name, marker in [("conversation.jsonl", "trajectory viewport"),
                         ("stations.json", "data viewport"), ("report.toml", "data viewport"),
                         ("pipeline.yaml", "data viewport")]:
        data = (portable / "Examples" / name).read_bytes()
        keys = ["ctrl+e"] if name.endswith("jsonl") else ["ctrl+e", "ctrl+e"]
        exercise(wine, binary, drive, name, data, keys + ["ctrl+Home", "space"], b" " + data, marker)
    chart = (portable / "Examples/Workspace.mmd").read_bytes()
    exercise(wine, binary, drive, "流程图.mmd", chart, [], None, "ok=true")
    exercise_long_trace(wine, binary, drive)
    subprocess.run([wine, installed / "Uninstall-Violet.exe", "/S"], check=True, **quiet)
    wait_until(lambda: not (installed / "Uninstall-Violet.exe").exists(), "Uninstall failed")
    assert not any((installed / name).exists() for name in files)
    assert note.read_bytes() == b"unrelated"
    print("PASS checksums, ZIP contents, per-user install, update and uninstall")


def main():
    if not __debug__ or "xvfb-run" not in os.environ.get("XAUTHORITY", ""):
        raise SystemExit("Use sh tools/smoke windows with Python assertions enabled")
    wine = shutil.which("wine64") or shutil.which("wine")
    server = shutil.which("wineserver") or "/usr/lib/x86_64-linux-gnu/wine/wineserver"
    if not wine or not Path(server).is_file():
        raise SystemExit("Wine and wineserver are required")
    parent = ROOT / "target/qa"
    parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix="windows-smoke-", dir=parent) as tmp:
        root = Path(tmp)
        for var, directory in [("HOME", "home"), ("WINEPREFIX", "wine"),
                               ("XDG_CONFIG_HOME", "config"), ("XDG_DATA_HOME", "data"),
                               ("XDG_CACHE_HOME", "cache"), ("XDG_RUNTIME_DIR", "runtime")]:
            (root / directory).mkdir(mode=0o700)
            os.environ[var] = str(root / directory)
        os.environ.pop("WAYLAND_DISPLAY", None)
        os.environ.update(VIOLET_TRACE="1", WINEDEBUG="-all", LIBGL_ALWAYS_SOFTWARE="1",
                          WINEDLLOVERRIDES="winemenubuilder.exe,mscoree,mshtml=d")
        try:
            test_packages(Path(sys.argv[1]).resolve(), root, wine, server)
        finally:
            subprocess.run([server, "-k"], timeout=15, check=False)
            subprocess.run([server, "-w"], timeout=20, check=False)


if __name__ == "__main__":
    main()
