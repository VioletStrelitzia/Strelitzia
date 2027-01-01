"""Explicit Linux desktop check for a trusted, prebuilt Fcitx5 Rime Wanxiang profile.
Synthetic text only. Use a separate X server, D-Bus, dictionary copy and HOME.
"""

import argparse
import json
import os
import re
import shutil
import statistics
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

from desktop import Window, storage_profile, x

BUS = """<busconfig>
 <type>session</type><listen>unix:tmpdir=/tmp</listen><auth>EXTERNAL</auth>
 <policy context="default"><allow own="*"/><allow send_destination="*"/>
 <allow receive_sender="*"/></policy>
</busconfig>"""
PROFILE = """[Groups/0]
Name=Default
Default Layout=us
DefaultIM=rime

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=rime
Layout=

[GroupOrder]
0=Default
"""


def settings(root, source, inline):
    data = root / "data/fcitx5/rime"
    allowed = {
        "build": (".bin", ".yaml"),
        "lua": (".lua",),
        "opencc": (".json", ".txt", ".ocd2"),
    }
    for folder, suffixes in allowed.items():
        for path in (source / folder).rglob("*"):
            if (
                path.is_file()
                and path.name.endswith(suffixes)
                and path.resolve() == path
            ):
                dest = data / path.relative_to(source)
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(path, dest)
    if not (data / "build/ice_wanxiang.table.bin").is_file():
        raise ValueError("Missing built ice_wanxiang dictionary")
    for name in (
        "default",
        "default.custom",
        "ice_wanxiang.schema",
        "rime_ice.schema",
        "melt_eng.schema",
        "radical_pinyin.schema",
        "symbols_caps_v",
        "symbols_v",
    ):
        file = source / (name + ".yaml")
        if file.is_file() and not file.is_symlink():
            shutil.copy2(file, data / file.name)
    (data / "user.yaml").write_text(
        "var:\n  previously_selected_schema: ice_wanxiang\n"
    )
    (data / "installation.yaml").write_text(
        "distribution_code_name: fcitx-rime\ninstallation_id: strelitzia_test\n"
    )
    cfg = root / "config/fcitx5"
    (cfg / "conf").mkdir(parents=True)
    (cfg / "profile").write_text(PROFILE)
    (cfg / "conf/xim.conf").write_text(f"UseOnTheSpot={inline}\n")


def remote(*args):
    return sp.check_output(["fcitx5-remote", *args], text=True, timeout=3).strip()


def bus(*args):
    return sp.check_output(
        ["gdbus", "call", "--session", *args], text=True, timeout=3
    ).strip()


def exercise(exe, base, daemon, inline):
    profile = base / storage_profile(exe)
    profile.mkdir(parents=True)
    (base / "cache").mkdir()
    (profile / "settings.toml").write_text(
        'width="focus"\nrestore_session=false\ntheme="dark"\nlanguage="zh-CN"\n'
    )
    note = base / "example.md"
    template = "**原位编辑**：{}\n\n> 🔭 中文与公式 $P(x,y)$。\n"
    note.write_bytes(template.format("").encode())
    win = Window(exe, base, [note], base / "cache")

    def key(*keys):
        x("key", "--delay", "36", *keys)
        time.sleep(0.08)

    def type_keys(value):
        x("type", "--delay", "27", value)
        time.sleep(0.09)

    def save(value):
        remote("-c")
        time.sleep(0.06)
        key("ctrl+s")
        win.until(
            lambda: note.read_bytes() == template.format(value).encode(), timeout=2
        )

    def confirm(value):
        if note.read_bytes() != template.format("").encode():
            raise ValueError("Unexpected automatic write")
        save(value)
        key("ctrl+z")
        save("")
        remote("-o")
        time.sleep(0.09)

    try:
        win.focus()
        win.wait("editor ready")
        win.wait("Markdown update")
        time.sleep(0.45)
        remote("-s", "rime")
        remote("-o")
        time.sleep(0.25)
        schema = bus(
            "--dest",
            "org.fcitx.Fcitx5",
            "--object-path",
            "/rime",
            "--method",
            "org.fcitx.Fcitx.Rime1.GetCurrentSchema",
        )
        if (
            remote("-n") != "rime"
            or "ice_wanxiang" not in schema
            or "ice_wanxiang.table.bin"
            not in Path(f"/proc/{daemon.pid}/maps").read_text()
        ):
            raise ValueError("Did not load the requested Rime schema")
        key("End")
        win.sync()
        start = len(win.events)
        type_keys("zhongwen")
        win.sync()
        if "Markdown update" in win.events[start:]:
            raise ValueError("Temporary composition caused document analysis")
        key("Escape")
        save("")
        remote("-o")
        time.sleep(0.09)
        type_keys("zhongwex")
        key("BackSpace", "n", "space")
        confirm("中文")
        type_keys("zhongwen")
        key("2")
        confirm("中温")
        type_keys("nihao")
        key("space", "period")
        save("你好。")
        key("ctrl+z", "ctrl+z")
        save("")
        win.sync()
        preedit = win.events.count("composing=true")
        if bool(preedit) != inline:
            raise ValueError("Unexpected XIM preedit mode")
        timings = [
            int(v)
            for v in re.findall(
                r'editor response kind="?preedit"? delta_us=(\d+)', win.events
            )
        ]
        print(
            json.dumps(
                {
                    "inline": inline,
                    "preedit_frames": preedit,
                    "responses": len(timings),
                    "median_us": statistics.median(timings) if timings else None,
                    "restored": True,
                }
            ),
            flush=True,
        )
    finally:
        win.close()


def isolated(exe, root, inline):
    if (
        "xvfb-run" not in os.environ.get("XAUTHORITY", "")
        or os.environ.get("HOME") != str(root)
        or not root.is_relative_to(Path(tempfile.gettempdir()))
        or not root.name.startswith("strelitzia-rime-")
    ):
        raise RuntimeError("Use the private launcher")
    if (
        bus(
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.NameHasOwner",
            "org.fcitx.Fcitx5",
        )
        != "(false,)"
    ):
        raise RuntimeError("Expected an empty bus")
    daemon = sp.Popen(
        [
            "fcitx5",
            "-D",
            "-u",
            "classicui",
            "--disable",
            "wayland,waylandim,notificationitem,notifications,clipboard,cloudpinyin,kimpanel,ibusfrontend",
        ],
        stdin=sp.DEVNULL,
        stdout=sp.DEVNULL,
        stderr=sp.DEVNULL,
    )
    try:
        for _ in range(50):
            if daemon.poll() is not None:
                raise RuntimeError("Fcitx5 stopped")
            if (
                bus(
                    "--dest",
                    "org.freedesktop.DBus",
                    "--object-path",
                    "/org/freedesktop/DBus",
                    "--method",
                    "org.freedesktop.DBus.NameHasOwner",
                    "org.fcitx.Fcitx5",
                )
                == "(true,)"
            ):
                break
            time.sleep(0.04)
        time.sleep(0.25)
        exercise(exe, root / "window", daemon, inline)
    finally:
        daemon.terminate()
        try:
            daemon.wait(3)
        except sp.TimeoutExpired:
            daemon.kill()
            daemon.wait()


def launch(exe, source, inline):
    with tempfile.TemporaryDirectory(prefix="strelitzia-rime-") as tmp:
        root = Path(tmp)
        (root / "runtime").mkdir(mode=0o700)
        settings(root, source, inline)
        (root / "bus.conf").write_text(BUS)
        env = {
            k: v
            for k, v in os.environ.items()
            if k in ("USER", "PATH", "LD_LIBRARY_PATH", "LANG", "LC_ALL", "TMPDIR")
        }
        env.update(
            HOME=tmp,
            XDG_CONFIG_HOME=str(root / "config"),
            XDG_DATA_HOME=str(root / "data"),
            XDG_STATE_HOME=str(root / "state"),
            XDG_CACHE_HOME=str(root / "cache"),
            XDG_RUNTIME_DIR=str(root / "runtime"),
            XMODIFIERS="@im=fcitx",
            XDG_SESSION_TYPE="x11",
            LANG="C.UTF-8",
            LC_ALL="C.UTF-8",
        )
        sp.run(
            [
                "xvfb-run",
                "-a",
                "-s",
                "-screen 0 1440x1000x24 -noreset -nolisten tcp",
                "dbus-run-session",
                "--config-file=" + str(root / "bus.conf"),
                "--",
                sys.executable,
                "-B",
                Path(__file__).resolve(),
                exe,
                "--child",
                root,
                *(["--inline"] if inline else []),
            ],
            cwd=root,
            env=env,
            check=True,
            timeout=25,
        )


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("executable", type=Path)
    cli.add_argument(
        "--rime",
        type=Path,
        help="Trusted local Rime data folder with compiled ice_wanxiang and Lua",
    )
    cli.add_argument("--child", type=Path, help=argparse.SUPPRESS)
    cli.add_argument("--inline", action="store_true", help=argparse.SUPPRESS)
    args = cli.parse_args()
    if not sys.platform.startswith("linux") or os.getenv("GITHUB_ACTIONS"):
        cli.error("Local Linux only")
    if args.child:
        isolated(args.executable, args.child, args.inline)
    elif args.rime:
        for mode in (False, True):
            launch(
                args.executable.resolve(strict=True),
                args.rime.resolve(strict=True),
                mode,
            )
    else:
        cli.error("Pass --rime with your trusted local Rime profile")
