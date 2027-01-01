"""Full and Lite are separate Cargo invocations so workspace feature unification cannot hide a bug."""

import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPO = "VioletStrelitzia/Strelitzia"


def gate():
    """Only an accepted push for this exact main commit authorizes distribution checks."""

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=ROOT, text=True).strip()

    if git("status", "--porcelain", "--untracked-files=normal"):
        raise ValueError("Release check requires a clean tree")
    sha = git("rev-parse", "HEAD")

    def api(route):
        return json.loads(
            subprocess.check_output(["gh", "api", f"repos/{REPO}/{route}"], cwd=ROOT)
        )

    if api("commits/main")["sha"] != sha:
        raise ValueError("Only the published main HEAD is eligible")
    runs = api(
        "actions/workflows/workstation.yml/runs?branch=main&event=push&head_sha=" + sha
    )["workflow_runs"]
    if not runs or runs[0]["head_sha"] != sha or runs[0]["conclusion"] != "success":
        raise ValueError(
            "Missing successful dual-platform run for this exact main commit"
        )
    jobs = api(f"actions/runs/{runs[0]['id']}/jobs")["jobs"]
    passed = {j["name"] for j in jobs if j["conclusion"] == "success"}
    if not {"native-ubuntu-24.04", "native-windows-2025", "release-checks"} <= passed:
        raise ValueError("A required native check is missing or skipped")
    print("Both platforms verified at", sha)


def smoke(exe, modules=None, trial=False):
    with tempfile.TemporaryDirectory() as tmp:
        iso = {
            name: tmp
            for name in (
                "LOCALAPPDATA",
                "APPDATA",
                "XDG_STATE_HOME",
                "XDG_CONFIG_HOME",
                "XDG_CACHE_HOME",
                "HOME",
                "USERPROFILE",
            )
        }

        def invoke(*args, success=True):
            p = subprocess.run(
                [exe, *args],
                check=False,
                cwd=tmp,
                env={**os.environ, **iso},
                capture_output=True,
                timeout=15,
                encoding="utf-8",
                errors="replace",
            )
            if (p.returncode == 0) != success:
                raise ValueError(
                    f"{args[0]} unexpected exit {p.returncode}: {p.stderr[:300]}"
                )
            return p.stdout

        edition = "Lite" if modules else "Full"
        if not invoke("--version").strip().endswith(edition):
            raise ValueError("Wrong binary selection")
        if invoke("--markdown-engine").strip() != "native":
            raise ValueError("Wrong Markdown engine")
        profile = (
            "violet-md-native" if trial else ("Violet" if os.name == "nt" else "violet")
        )
        if invoke("--profile-name").strip() != profile:
            raise ValueError("Unexpected state profile")
        if invoke("--font-license") != (ROOT / "assets/fonts/OFL.txt").read_text(
            "utf-8"
        ):
            raise ValueError("Missing font notice")
        if not modules:
            if invoke("--modules").count("=Built in") != 2:
                raise ValueError("Full lost native modules")
            return

        def verified(expected):
            status = invoke("--modules")
            for name in ("trajectory", "ssh"):
                options = (
                    ["Installed", "Active"] if name in expected else ["Not installed"]
                )
                if not any(f"{name}={value}" in status for value in options):
                    raise ValueError("Unexpected module status: " + status[:150])

        verified(set())
        invalid = Path(tmp) / "truncated.vmod"
        invalid.write_bytes(b"bad module")
        invoke("--install-module", "ssh", invalid, success=False)
        verified(set())
        for name in ("trajectory", "ssh"):
            invoke("--install-module", name, modules / f"{name}.vmod")
            verified({name})
            invoke("--uninstall-module", name)
            verified(set())
        for name in ("trajectory", "ssh"):
            invoke("--install-module", name, modules / f"{name}.vmod")
        verified({"trajectory", "ssh"})
        invoke("--install-module", "python")
        if "python=Installed" not in invoke("--modules"):
            raise ValueError("Language definitions did not install")


def raster_dependencies():
    """Only the pixel oracle may pull the older PNG renderer into tests."""
    for edition in ("lite", "full"):
        cmd = [
            "cargo", "tree", "--locked", "--offline", "-p", "violet-app",
            "--no-default-features", "--edges", "normal", "--prefix", "none",
        ]
        if edition == "full":
            cmd.extend(["--features", "full"])
        output = subprocess.check_output(cmd, cwd=ROOT).decode("utf-8")
        libraries = {}
        for row in output.splitlines():
            pair = row.split()
            if len(pair) >= 2 and pair[0] in {"tiny-skia", "png", "ratex-render"}:
                libraries.setdefault(pair[0], set()).add(pair[1])
        if "ratex-render" in libraries or any(
            len(libraries.get(name, ())) != 1 for name in ("png", "tiny-skia")
        ):
            raise ValueError(f"Check the {edition} raster dependency graph: {libraries}")


def check_editions():
    os.chdir(ROOT)
    target = Path(os.getenv("CARGO_TARGET_DIR", ROOT / "target")).resolve()
    windows = os.name == "nt"
    exe = target / "debug" / ("violet.exe" if windows else "violet")

    def run(*command, **env):
        subprocess.run(command, check=True, env={**os.environ, **env})

    if not windows and not sys.platform.startswith("linux"):
        raise ValueError("Expected Windows or Linux")
    run("cargo", "fmt", "--all", "--", "--check")
    run(sys.executable, "-B", "tools/dev.py", "docs-check")
    run(
        sys.executable,
        "-B",
        "-m",
        "unittest",
        "discover",
        "-s",
        "benchmarks",
        "-p",
        "test_*.py",
    )
    run(sys.executable, "-B", "tools/test-snapshot.py")
    if not windows:
        run("node", "--test", *sorted(ROOT.glob("benchmarks/*.test.mjs")))
        with tempfile.TemporaryDirectory() as scratch:
            for unit in ("first_delivery", "frame_input"):
                program = Path(scratch) / unit
                run(
                    "rustc",
                    "--edition=2024",
                    "--test",
                    f"tools/{unit}.rs",
                    "-o",
                    program,
                )
                run(program, "--quiet")
    run("cargo", "test", "--workspace", "--locked", "-q")
    editions(run, exe, windows)
    # A cold native runner has no registry cache until Cargo has built both.
    raster_dependencies()
    run(sys.executable, "-B", "tools/dev.py", "md-diff", "--ci", "--fetch-inputs")


def editions(run, exe, windows):
    run(
        "cargo",
        "build",
        "--locked",
        "-p",
        "violet-trajectory-module",
        "-p",
        "violet-ssh-module",
    )
    with tempfile.TemporaryDirectory() as tmp:
        # Disposable checking builds. Shipping modules must use tools/modules.py instead.
        for name in ("trajectory", "ssh"):
            lib = f"violet_{name}.dll" if windows else f"libviolet_{name}.so"
            shutil.copyfile(exe.parent / lib, Path(tmp) / f"{name}.vmod")
        build = [
            "cargo",
            "build",
            "--locked",
            "-p",
            "violet-app",
            "--bin",
            "violet",
            "--no-default-features",
        ]
        run(*build, VIOLET_MODULES=tmp)
        smoke(exe, Path(tmp))
        run(*build, "--features", "full")
        smoke(exe)
    run("cargo", "build", "--locked", "-p", "violet-app", "--bin", "violet")
    smoke(exe, trial=True)


if __name__ == "__main__":
    check_editions()
