"""Pinned, non-publishing builds and resource accounting for short local iterations."""

import hashlib
import json
import os
import platform
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "target"
DEV = TARGET / "dev"
GIB = 1 << 30
SECONDS = 120
EXE = "violet.exe" if os.name == "nt" else "violet"


def environment():
    env = dict(os.environ)
    config = TARGET / "local.toml"
    options = tomllib.loads(config.read_text("utf-8")) if config.exists() else {}
    # Never look for tools in a sibling checkout without an explicit local setting.
    path = env.get("STRELITZIA_DEPOT", options.get("depot"))
    if options.get("native_bin"):
        native = Path(options["native_bin"])
        if not native.is_absolute() or not native.is_dir():
            raise ValueError("Expected absolute native_bin")
        env["PATH"] = str(native) + os.pathsep + env["PATH"]
    if path:
        depot = (ROOT / path).resolve(strict=True)
        rust = depot / "toolchains/toolchains/stable-x86_64-unknown-linux-gnu/bin"
        if (rust / "rustc").is_file():
            env.update(RUSTUP_HOME=str(depot / "toolchains"), RUSTUP_TOOLCHAIN="stable")
            env["PATH"] = str(rust) + os.pathsep + env["PATH"]
        if (depot / "cargo-home/registry").is_dir():
            env["CARGO_HOME"] = str(depot / "cargo-home")
        for key, value in [
            ("LIBRARY_PATH", "native"),
            ("PATH", "qa/sys/usr/bin"),
            ("LD_LIBRARY_PATH", "qa/sys/usr/lib/x86_64-linux-gnu"),
        ]:
            if (depot / value).is_dir():
                env[key] = os.pathsep.join(filter(None, [str(depot / value), env.get(key)]))
    env.update(
        CARGO_TARGET_DIR=str(DEV),
        RUST_FONTCONFIG_DLOPEN="1",
        CARGO_INCREMENTAL="0" if env.get("GITHUB_ACTIONS") == "true" else "1",
        CARGO_NET_OFFLINE="true",
    )
    env.setdefault("CARGO_BUILD_JOBS", "4")
    return env


def digest(path):
    with Path(path).open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def git(*args):
    return subprocess.check_output(["git", "--no-optional-locks", *args], cwd=ROOT)


def changes():
    paths = git("diff", "--name-only", "-z", "HEAD", "--")
    paths += git("ls-files", "-z", "--others", "--exclude-standard")
    return sorted({os.fsdecode(x) for x in paths.split(b"\0") if x})


def affected(files):
    areas = set()
    for f in files:
        if (
            f.startswith("docs/")
            and not f.startswith(
                (
                    "docs/example/",
                    "docs/data/",
                    "docs/tex/",
                    "docs/traces/",
                    "docs/settings.",
                    "docs/code/",
                )
            )
            or f.endswith(".md")
            and "/" not in f
        ):
            areas.add("docs")
        elif f.startswith(
            (
                "crates/violet-markdown",
                "crates/violet-document/src/incremental",
                "crates/violet-document/src/markdown",
                "crates/violet-document/src/input",
                "crates/violet-document/examples/md_",
                "tools/lab/md_",
                "tools/lab/markdown",
            )
        ):
            areas.add("markdown")
        elif f.startswith(("tools/lab/", "benchmarks/", "tools/dev.py", ".github/")):
            areas.add("lab")
        elif any(
            s in f
            for s in (
                "violet-reader",
                "/tex",
                "/reading",
                "/book",
                "annotation",
                "quick-pdf",
                "/tiles.rs",
                "Spiral-study",
                ".epub",
                "citation",
            )
        ):
            areas.add("reader")
        elif any(
            s in f
            for s in (
                "violet-workspace",
                "/review",
                "/search",
                "/jobs/",
                "/session",
                "/navigation",
                "/pause",
                "/file_tree",
            )
        ):
            areas.add("search")
        elif any(s in f for s in ("violet-records", "/trajectory", "/trace", "rollout.jsonl")):
            areas.add("trace")
        elif any(s in f for s in ("/data", "sheet", "xlsx")):
            areas.add("data")
        elif f.startswith(("crates/violet-core/", "crates/violet-editor/")):
            areas.add("edit")
        elif f.startswith("crates/violet-workbench/"):
            areas.add("workbench")
        else:
            areas.add("app")
    return areas or {"app"}


def tool_id(env):
    version = subprocess.check_output(["rustc", "-vV"], text=True, env=env).strip()
    options = {
        k: v
        for k, v in env.items()
        if k
        in (
            "RUSTFLAGS",
            "CARGO_ENCODED_RUSTFLAGS",
            "RUSTC",
            "CARGO_BUILD_TARGET",
            "RUSTC_WRAPPER",
            "CFLAGS",
            "CARGO_INCREMENTAL",
        )
        or k.startswith(("CARGO_PROFILE_DEV_", "CARGO_TARGET_"))
    }
    key = [
        version,
        platform.machine(),
        sys.platform,
        options,
        digest(ROOT / "Cargo.lock"),
        tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["profile"]["dev"],
        "dev-full",
        tomllib.loads((ROOT / "crates/violet-app/Cargo.toml").read_text("utf-8"))["features"][
            "default"
        ],
    ]
    return hashlib.sha256(json.dumps(key, sort_keys=True).encode()).hexdigest()


def space():
    """Measure new caches only. Count each inode once, never follow links or count old assets."""
    groups = {
        "linux_dev": [DEV, TARGET / "debug"],
        "packed": [TARGET / "packed", TARGET / "release", TARGET / "gpui"],
        "windows": [TARGET / "windows", TARGET / "x86_64-pc-windows-gnu"],
        "lab": [TARGET / "lab", TARGET / "qa"],
    }
    # Account for future profiles and private benchmark directories as well.
    known = {item.name for paths in groups.values() for item in paths}
    protected = {
        "archives",
        "toolchains",
        "native",
        "cargo-home",
        "baselines",
        "r2",
        "startup",
    }
    groups["other"] = (
        [p for p in TARGET.iterdir() if p.is_dir() and p.name not in known | protected]
        if TARGET.exists()
        else []
    )
    seen = set()
    sizes = {}
    for group, paths in groups.items():
        total = 0
        for p in paths:
            if p.is_symlink():
                raise ValueError(f"Unexpected linked cache directory: {p.name}")
            for directory, _, names in os.walk(p, followlinks=False):
                for name in [".", *names]:
                    try:
                        s = os.lstat(os.path.join(directory, name))
                    except FileNotFoundError:
                        continue
                    if (s.st_dev, s.st_ino) in seen:
                        continue
                    seen.add((s.st_dev, s.st_ino))
                    total += s.st_blocks * 512 if hasattr(s, "st_blocks") else s.st_size
        sizes[group] = total
    used = sum(sizes.values())
    return {
        "cache_bytes": used,
        "by_group": sizes,
        "limit_bytes": 8 * GIB,
        "status": "over" if used > 8 * GIB else "warn" if used >= 7 * GIB else "ok",
        "free_bytes": shutil.disk_usage(ROOT).free,
    }


def source_id():
    """Working tree digest includes staged, unstaged and newly created build inputs."""
    result = hashlib.sha256()
    for name in sorted(
        set(
            git(
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
                "crates",
                "modules",
                "assets",
                "docs/example",
                "docs/tex",
                "docs/traces",
                "docs/data",
                "docs/settings.example.toml",
                "Cargo.toml",
                "Cargo.lock",
            ).split(b"\0")
        )
    ):
        p = ROOT / os.fsdecode(name)
        if name and p.is_file() and not p.is_symlink():
            result.update(name + b"\0" + bytes.fromhex(digest(p)))
    return result.hexdigest()


def save_report(dest, doc):
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=dest.parent, delete=False) as f:
        f.write((json.dumps(doc, ensure_ascii=False, indent=2) + "\n").encode())
    os.replace(f.name, dest)


class Run:
    def __init__(self, budget=SECONDS):
        self.env = environment()
        self.start = time.monotonic()
        self.deadline = self.start + budget
        self.stages = []
        self.profile = tool_id(self.env)

    def remaining(self):
        left = self.deadline - time.monotonic()
        if left <= 0:
            raise TimeoutError("Verification budget exhausted")
        return left

    def run(self, label, *cmd, capture=False, env=None):
        self.remaining()
        start = time.monotonic()
        if sys.platform.startswith("linux"):
            import resource

            usage = resource.getrusage(resource.RUSAGE_CHILDREN)
        print(f"→ {label}", flush=True)
        proc = subprocess.Popen(
            cmd,
            cwd=ROOT,
            env=env or self.env,
            start_new_session=True,
            stdout=subprocess.PIPE if capture else None,
        )
        try:
            out, _ = proc.communicate(timeout=self.remaining())
        except (subprocess.TimeoutExpired, TimeoutError, KeyboardInterrupt) as e:
            if os.name == "posix":
                try:
                    os.killpg(proc.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
            else:
                proc.terminate()
            try:
                proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                if os.name == "posix":
                    os.killpg(proc.pid, signal.SIGKILL)
                else:
                    proc.kill()
                proc.wait()
            raise TimeoutError(f"Incomplete stage: {label}") from e
        finally:
            stage = {
                "stage": label,
                "seconds": round(time.monotonic() - start, 3),
                "exit": proc.returncode,
            }
            if sys.platform.startswith("linux"):
                now = resource.getrusage(resource.RUSAGE_CHILDREN)
                stage.update(
                    child_cpu_s=round(
                        (now.ru_utime + now.ru_stime) - (usage.ru_utime + usage.ru_stime),
                        3,
                    ),
                    read_blocks=now.ru_inblock - usage.ru_inblock,
                    written_blocks=now.ru_oublock - usage.ru_oublock,
                    largest_child_so_far_kib=now.ru_maxrss,
                )
            self.stages.append(stage)
        if proc.returncode:
            raise subprocess.CalledProcessError(proc.returncode, cmd)
        return out

    def build(self):
        raw = self.run(
            "incremental build",
            "cargo",
            "build",
            "--locked",
            "--offline",
            "--bin",
            "violet",
            "--message-format=json-render-diagnostics",
            capture=True,
        )
        outputs = [json.loads(line) for line in raw.splitlines()]
        crates = {
            r["package_id"]
            for r in outputs
            if r.get("reason") == "compiler-artifact" and not r["fresh"]
        }
        self.stages[-1]["rebuilt_packages"] = len(crates)
        (binary,) = [
            Path(r["executable"])
            for r in outputs
            if r.get("executable") and r["target"]["name"] == "violet"
        ]
        if binary.resolve() != (DEV / "debug" / EXE).resolve():
            raise ValueError("Unexpected Cargo output. Use the native dev profile.")
        return binary

    def desktop(self, image, area, baseline=None):
        if not sys.platform.startswith("linux"):
            raise RuntimeError("The desktop probe needs Linux/Xvfb")
        env = self.env.copy()
        env.pop("WAYLAND_DISPLAY", None)
        # Keep desktop portals, secrets and FUSE helpers out of the verification host.
        env["DBUS_SESSION_BUS_ADDRESS"] = "unix:path=/nonexistent-strelitzia-bus"
        if not shutil.which("xvfb-run", path=env["PATH"]):
            raise RuntimeError("Missing xvfb-run and xdotool. See the development guide.")
        opts = (
            ["--baseline", baseline, "--seconds", str(min(20, self.remaining()))]
            if baseline
            else []
        )
        driver = (
            [ROOT / "tools/lab/reading_flow.py", image]
            if area == "reading-flow"
            else [ROOT / "tools/lab/md_desktop.py", image, "--events", "8", *opts]
            if area == "markdown"
            else [ROOT / "tools/lab/desktop.py", image, area, *opts]
        )
        data = self.run(
            "isolated desktop",
            "xvfb-run",
            "-a",
            "-s",
            "-screen 0 1440x1000x24 -noreset -nolisten tcp",
            sys.executable,
            "-B",
            *driver,
            env=env,
            capture=True,
        )
        return json.loads(data.splitlines()[-1])


def baseline(current, profile):
    folder = TARGET / "lab/baseline"
    for suffix in ("green", "prior"):
        path, meta = folder / suffix / EXE, folder / suffix / "image.json"
        if not meta.is_file() or not path.is_file() or path.is_symlink():
            continue
        info = json.loads(meta.read_bytes())
        if (
            info["profile"] == profile
            and info["sha256"] != current
            and digest(path) == info["sha256"]
        ):
            return path
    return None


def pin(binary, info):
    dest = TARGET / "lab/baseline"
    dest.mkdir(parents=True, exist_ok=True)
    green, prior = dest / "green", dest / "prior"
    if (green / "image.json").exists() and json.loads((green / "image.json").read_bytes()) == info:
        return
    with tempfile.TemporaryDirectory(dir=dest) as tmp:
        stage = Path(tmp) / "verified"
        stage.mkdir()
        shutil.copy2(binary, stage / EXE)
        if digest(stage / EXE) != info["sha256"]:
            raise ValueError("Program changed during verification")
        save_report(stage / "image.json", info)
        if green.exists():
            if prior.is_dir():
                # Rotate only this tool's own two files, never an unknown directory tree.
                if prior.is_symlink() or {p.name for p in prior.iterdir()} != {
                    EXE,
                    "image.json",
                }:
                    raise ValueError("Unexpected files in prior baseline")
                (prior / EXE).unlink()
                (prior / "image.json").unlink()
                prior.rmdir()
            green.rename(prior)
        stage.rename(green)
