"""Opt-in, bounded large-input lab. Never staged by quick or check."""

import json
import shutil
import sys

from .build import ROOT, TARGET, digest, save_report
from .markdown import EXE, RESULTS, ensure_budget

MIB = 1 << 20
SIZES = (
    MIB,
    10 * MIB,
    20 * MIB - 1,
    20 * MIB,
    20 * MIB + 1,
    50 * MIB,
    100 * MIB - 1,
    100 * MIB,
)


def optimized(run, name="markdown_cost", *, directory=None):
    ensure_budget()
    dest = TARGET / "packed"
    env = dict(
        run.env,
        CARGO_TARGET_DIR=str(dest),
        CARGO_INCREMENTAL="0",
        VIOLET_RELEASE="1",
        CARGO_PROFILE_RELEASE_OPT_LEVEL="s",
        CARGO_PROFILE_RELEASE_LTO="thin",
    )
    cargo = ["cargo"]
    if sys.platform.startswith("linux"):
        cargo = ["sh", "tools/cargo-local"]
        env.update(VIOLET_TUNED_GPUI="1")
    run.run(
        "optimized native " + name,
        *cargo,
        "build",
        "--locked",
        "--offline",
        "--release",
        "-p",
        "violet-document",
        "--no-default-features",
        "--features",
        "trajectory",
        "--example",
        name,
        env=env,
    )
    built = dest / "release/examples" / (name + EXE)
    directory = RESULTS if directory is None else directory
    directory.mkdir(parents=True, exist_ok=True)
    binary = directory / (name + "-native" + EXE)
    if not binary.exists() or digest(built) != digest(binary):
        shutil.copy2(built, binary)
    if digest(binary) != digest(built):
        raise RuntimeError("Changed driver during copying")
    ensure_budget()
    return binary


def large(run, desktop=None):
    binary = optimized(run)
    rows = []
    for size in SIZES:
        raw = run.run(
            f"window and transaction {size} B",
            binary,
            "--large",
            str(size),
            "--heap",
            capture=True,
        )
        r = json.loads(raw)
        if (
            r["bytes"] != size
            or r["windowed"] != (size > 20 * MIB)
            or not r["undo"]
            or r["verified_views"] < 378
        ):
            raise ValueError("Incomplete window check")
        if r["windowed"] and (
            r["scan_bytes"] != size
            or r["truncated"]
            or r["peak_bytes"] > 16 * MIB
            or r["held_bytes"] > 32 * MIB
        ):
            raise ValueError("Incomplete window or budget overrun")
        rows.append(r)
        print(
            {
                k: r[k]
                for k in ("bytes", "first_us", "complete_us", "edit_us", "peak_bytes")
            }
        )
    result = {"profile": "optimized", "program": digest(binary), "rows": rows}
    if desktop:
        exe = desktop.resolve(strict=True)
        if not sys.platform.startswith("linux") or not shutil.which(
            "xvfb-run", path=run.env.get("PATH")
        ):
            raise ValueError(
                "The optional native desktop operation requires Linux and Xvfb"
            )
        if (
            run.run("engine", exe, "--markdown-engine", capture=True).strip()
            != b"native"
        ):
            raise ValueError("Use the native trial for large Markdown")
        env = dict(
            run.env, DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent-strelitzia-bus"
        )
        env.pop("WAYLAND_DISPLAY", None)
        out = run.run(
            "private 100 MiB desktop",
            "xvfb-run",
            "-a",
            "-s",
            "-screen 0 1440x1000x24 -noreset -nolisten tcp",
            sys.executable,
            "-B",
            ROOT / "tools/lab/md_window_desktop.py",
            exe,
            str(100 * MIB),
            env=env,
            capture=True,
        )
        result["desktop"] = dict(json.loads(out), sha256=digest(exe))
        print(result["desktop"])
    save_report(RESULTS / "large.json", result)
    ensure_budget()
