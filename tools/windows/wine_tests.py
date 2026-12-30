"""Run only the exact cross-compiled test executables listed by Cargo."""

import json
import os
import re
import subprocess
from hashlib import sha256
from pathlib import Path
from zipfile import ZipFile


def run_units(directory, root, wine, server):
    assert __debug__ and Path(os.environ["WINEPREFIX"]) == root / "wine"
    archive = Path(os.environ["VIOLET_WINE_GIT_ZIP"]).resolve()
    expected = os.environ["VIOLET_WINE_GIT_SHA256"]
    if sha256(archive.read_bytes()).hexdigest() != expected:
        raise ValueError("Unexpected MinGit binary")
    rows = json.loads((directory / "violet-tests.json").read_text("utf-8"))
    if not {
        "violet",
        "violet_core",
        "violet_document",
        "violet_editor",
        "violet_workspace",
        "violet_modules",
        "violet_records",
    }.issubset({row["name"] for row in rows}):
        raise ValueError("Incomplete unit test set")
    quiet = {"stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "timeout": 120, "cwd": root}
    subprocess.run([server, "-p240"], check=True, **quiet)
    subprocess.run([wine, "wineboot.exe", "-i"], check=True, **quiet)
    git = root / "wine/drive_c/MinGit"
    with ZipFile(archive) as contents:
        contents.extractall(git)
    os.environ.update(
        WINEPATH=r"C:\MinGit\cmd",
        GIT_CONFIG_NOSYSTEM="1",
        GIT_CONFIG_GLOBAL="NUL",
        GIT_TERMINAL_PROMPT="0",
    )
    subprocess.run([wine, git / "cmd/git.exe", "--version"], check=True, **quiet)

    def test(row, *flags):
        exe = (directory / row["path"]).resolve()
        if (
            not exe.is_relative_to(directory)
            or exe.suffix != ".exe"
            or sha256(exe.read_bytes()).hexdigest() != row["sha256"]
        ):
            raise ValueError(f"Unexpected Windows test for {row['name']}")
        print("Running", row["name"], *flags, flush=True)
        run = subprocess.run(
            [wine, exe, "--test-threads=2", *flags],
            stdin=subprocess.DEVNULL,
            cwd=root,
            capture_output=True,
            timeout=180,
            check=False,
        )
        data = (run.stdout + run.stderr).decode("utf-8", errors="replace")
        match = re.search(r"test result: ok\. (\d+) passed; 0 failed; (\d+) ignored", data)
        if run.returncode or not match or (flags and match[1] != "1"):
            print(data[-2200:], flush=True)
            raise ValueError(f"Test failure in {row['name']}")
        print(match[0], flush=True)
        return int(match[1])

    total = sum(test(row) for row in rows)
    print("PASS Windows regular", total, flush=True)
    for name, special in [
        ("violet_editor", "reverse_lookup"),
        ("violet_workspace", "large_trace_rechecks"),
    ]:
        (row,) = [row for row in rows if row["name"] == name]
        test(row, "--ignored", special)
    print("PASS Windows optional 2", flush=True)
