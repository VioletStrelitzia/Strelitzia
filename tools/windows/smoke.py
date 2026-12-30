"""Run sh tools/smoke windows after packaging. Only a new private Wine prefix is used."""
import os
import shutil
import subprocess
import sys
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic, sleep
from zipfile import ZipFile

from package import ROOT, SAMPLES
from package import STEM as BASE_STEM

LITE = os.environ.get("VIOLET_EDITION") == "lite"
STEM = BASE_STEM + ("-lite" if LITE else "")


def check_zip(folder, dest):
    archive = folder / (STEM + ".zip")
    setup = folder / (STEM + "-setup.exe")
    inputs = [archive, setup]
    if LITE:
        inputs.extend(folder / f"{STEM}-{kind}.vmod" for kind in ("trajectory", "ssh"))
    checksums = "".join(f"{sha256(p.read_bytes()).hexdigest()}  {p.name}\n"
                        for p in inputs)
    assert checksums == (folder / (STEM + "-SHA256SUMS.txt")).read_text("ascii")
    files = ["Violet.exe", "README.txt", "Fonts-OFL.txt", "ThirdPartyNotices.txt", "LICENSE.txt"]
    examples = [Path(p).name for p in SAMPLES] + ["conversation.jsonl"]
    members = ["Strelitzia/" + p for p in files] + ["Strelitzia/Examples/" + p for p in examples]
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


def exercise(wine, binary, drive, name, data, keys, edited, expect=None, ready=None, readonly=False, *, external=None):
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

    def save_and_check(before, after, phase):
        # Wine's ReplaceFileW can temporarily move the old name out of
        # the directory. Count any observations of that gap. A third byte
        # sequence, a persistent absence, or a backup left behind all fail.
        gaps = 0
        started = monotonic()
        def published():
            nonlocal gaps
            try:
                current = doc.read_bytes()
            except FileNotFoundError:
                gaps += 1
                if monotonic()-started>2:
                    raise AssertionError(f"Missing destination after {phase}: {name}") from None
                return False
            if current != before and current != after:
                raise AssertionError(f"Partial or unexpected bytes during {phase}: {name}")
            return current == after
        key("ctrl+s")
        wait_until(published, f"{phase} failed for {name}")
        wait_until(lambda: not list(doc.parent.glob(".violet-save-*")), "Previous file left behind")
        if gaps:
            print(f"Observed missing-name samples during {phase} for {name}: {gaps}", flush=True)
        assert doc.read_bytes() == after

    with log.open("wb") as out:
        app = subprocess.Popen([wine, binary, "C:\\Violet 示例\\" + name], cwd=drive,
                               stdout=out, stderr=subprocess.STDOUT)
        try:
            wait_until(lambda: app.poll() is not None or "window drawn" in trace(),
                       f"Window did not draw for {name}")
            assert app.poll() is None, trace()[-800:]
            sleep(.8)
            window = x("search", "--onlyvisible", "--name", "^(Violet|Strelitzia)$").splitlines()[0]
            x("windowfocus", "--sync", window)
            if ready:
                wait_until(lambda: ready in trace(), f"Missing {ready} in {name}")
            if external is not None:
                # No F5. An edit and save below must use the externally
                # replaced bytes, including the BOM and line endings.
                doc.write_bytes(external)
                sleep(1.2)
                data = external
            for chord in keys:
                key(chord)
            if expect:
                wait_until(lambda: expect in trace(), f"Missing {expect} in {name}")
            if readonly:
                assert "editor ready" not in trace(), f"Unexpectedly editable: {name}"
            if edited is not None:
                assert doc.read_bytes() == data, f"Unexpected write before Ctrl+S in {name}"
                save_and_check(data, edited, "Save")
                key("ctrl+z")
                save_and_check(edited, data, "Undo")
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
    portable = root / "Strelitzia"
    drive = root / "wine/drive_c"
    quiet = {"cwd": root, "stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "timeout": 90}
    # Start the private server first. Running wineboot first can leave the
    # default server alive and prevent us from setting its lifetime.
    subprocess.run([server, "-p90"], check=True, **quiet)
    subprocess.run([wine, "wineboot.exe", "-i"], check=True, **quiet)
    (drive / "Violet 示例").mkdir()
    from review import exercise_review
    exercise_review(wine, portable / "Violet.exe", drive, wait_until)
    external = "\ufeff更新 🪶\r\nlatest".encode()
    exercise(wine, portable / "Violet.exe", drive, ".tmp-记录.txt", b"before",
             ["ctrl+End", "x"], external + b"x", ready="editor ready", external=external)
    if LITE:
        def module(*args, success=True):
            result = subprocess.run([wine, portable/"Violet.exe", *args], cwd=root, capture_output=True, timeout=30, check=False)
            assert (result.returncode == 0) == success, (args, result.stderr[-240:])
            return result.stdout.decode("utf-8",errors="replace")
        assert "trajectory=Not installed" in module("--modules")
        for kind in ("trajectory","ssh"):
            shutil.copyfile(folder/f"{STEM}-{kind}.vmod", drive/f"{kind}.vmod")
        module("--install-module", "ssh", r"C:\trajectory.vmod", success=False)
        module("--install-module", "ssh", r"C:\ssh.vmod")
        assert "ssh=Installed" in module("--modules")
        module("--disable-module", "ssh")
        assert "ssh=Disabled" in module("--modules")
        module("--enable-module", "ssh")
        assert "ssh=Installed" in module("--modules")
        module("--install-module", "trajectory", r"C:\trajectory.vmod")
        assert "trajectory=Installed" in module("--modules")
        module("--uninstall-module", "ssh")
        assert "ssh=Not installed" in module("--modules")
        module("--install-module", "ssh", r"C:\ssh.vmod")
        print("PASS Windows Lite offline loading, mismatched package and independent uninstall")
    text = (portable / "Examples/typography.md").read_text("utf-8").replace("\n", "\r\n").encode()
    bom = b"\xef\xbb\xbf"
    exercise(wine, portable / "Violet.exe", drive, "坐标.md", bom + text,
             ["ctrl+shift+e", "ctrl+shift+e", "ctrl+e", "ctrl+Home", "x"], bom + b"x" + text)
    preserved = {}
    if os.environ.get("VIOLET_UPGRADE")=="1":
        previous=ROOT/"dist/Violet-0.1.2-windows-x64-setup.exe"
        assert sha256(previous.read_bytes()).hexdigest()=="1649333a8772ce3cfc9270fb9b84c63cddc00600606cce3a01f38ff7881e838d"
        subprocess.run([wine,previous,"/S"],check=True,**quiet)
        old,=(drive/"users").glob("*/AppData/Local/Programs/Violet/Violet.exe")
        appdata=old.parents[3]
        for path,data in [(old.parent/"notes.md","大纲 🦀\r\n"),
                          (appdata/"Roaming/Violet/settings.toml",'theme = "light"\n'),
                          (appdata/"Local/Violet/State/test.draft","unchanged fixture\n")]:
            path.parent.mkdir(parents=True,exist_ok=True)
            path.write_bytes(data.encode())
            preserved[path]=data.encode()
        if LITE:
            full=folder/(BASE_STEM+"-setup.exe")
            checksums=(folder/(BASE_STEM+"-SHA256SUMS.txt")).read_text(encoding="ascii")
            assert f"{sha256(full.read_bytes()).hexdigest()}  {full.name}\n" in checksums
            subprocess.run([wine,full,"/S"],check=True,**quiet)
        assert all(path.read_bytes()==data for path,data in preserved.items())
    subprocess.run([wine, setup, "/S"], check=True, **quiet)
    binary, = (drive / "users").glob("*/AppData/Local/Programs/Violet/Violet.exe")
    if os.environ.get("VIOLET_PROBE_EXE"):
        probe=drive/"violet-probe.exe"
        shutil.copyfile(Path(os.environ["VIOLET_PROBE_EXE"]),probe)
        capture=subprocess.run([wine,probe,"C:\\"+str(binary.relative_to(drive)).replace("/","\\"),"1"],
                               capture_output=True,timeout=100,cwd=drive,text=True,check=False)
        assert capture.returncode==0,(capture.stdout[-540:],capture.stderr[-1900:])
        values=[l.split(",") for l in capture.stdout.splitlines() if l.startswith("wine,")]
        assert len(values)==6 and all(int(r[4])>0 and int(r[5])>0 and int(r[10])>0 for r in values),values
        print("PASS startup probe in Wine",len(values),"rows")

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
    if preserved:
        assert all(path.read_bytes()==data for path,data in preserved.items())
        print("PASS 0.1.2 upgrade, notes, preferences and recovery fixture")
    if LITE:
        assert "trajectory=Installed" in module("--modules") and "ssh=Installed" in module("--modules")
        print("PASS offline modules kept across install and uninstall")
    print("PASS checksums, ZIP contents, per-user install, update and uninstall")


def main():
    if not __debug__ or "xvfb-run" not in os.environ.get("XAUTHORITY", ""):
        raise SystemExit("Use sh tools/smoke windows with Python assertions enabled")
    wine = shutil.which("wine64") or shutil.which("wine")
    server = shutil.which("wineserver") or "/usr/lib/x86_64-linux-gnu/wine/wineserver"
    if not wine or not Path(server).is_file():
        raise SystemExit("Wine and wineserver are required")
    parent = Path(os.environ.get("VIOLET_WINE_TEMP", ROOT / "target/qa"))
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
            if sys.argv[1]=="--review":
                from review import exercise_review
                rounds = int(os.environ.get("VIOLET_REVIEW_ROUNDS", "5"))
                assert 1 <= rounds <= 30
                check_zip(Path(sys.argv[2]).resolve(), root)
                quiet = {"cwd": root, "stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "timeout": 90}
                subprocess.run([server, "-p240"], check=True, **quiet)
                subprocess.run([wine, "wineboot.exe", "-i"], check=True, **quiet)
                for number in range(1, rounds + 1):
                    exercise_review(wine, root / "Strelitzia/Violet.exe", root / "wine/drive_c", wait_until, number)
            elif sys.argv[1]=="--measure":
                from measure import measure
                measure(Path(sys.argv[2]).resolve(), root, wine, server, exercise)
            elif sys.argv[1]=="--units":
                from wine_tests import run_units
                run_units(Path(sys.argv[2]).resolve(), root, wine, server)
            else:
                test_packages(Path(sys.argv[1]).resolve(), root, wine, server)
        finally:
            subprocess.run([server, "-k"], timeout=15, check=False)
            subprocess.run([server, "-w"], timeout=20, check=False)


if __name__ == "__main__":
    main()
