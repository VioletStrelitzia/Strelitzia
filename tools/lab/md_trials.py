"""Build two isolated Full trial images, never install, tag or publish them."""

import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile

from .build import ROOT, TARGET, digest, environment, git, save_report
from .markdown import ensure_budget
from .native import smoke

TRIAL = ROOT / "dist/0.3-dev/markdown-engine"
ENGINES = ("reference", "native")
HOSTS = {
    "linux-x64": ("x86_64-unknown-linux-gnu", "violet"),
    "windows-x64": ("x86_64-pc-windows-msvc", "Violet.exe"),
}
FILES = ("LICENSE.txt", "Fonts-OFL.txt", "README.txt", "Example.md", "ThirdPartyNotices.txt")


def sources():
    """Hash the build inputs, including fonts, tables and platform patches."""
    included = [
        "Cargo.lock",
        "Cargo.toml",
        "assets",
        "modules",
        "crates",
        "tools/*.patch",
        "tools/*.rs",
        "tools/*.toml",
        "tools/windows/build.py",
        "tools/gpui.py",
        "tools/rope_profile.py",
        "tools/grammar_tables.py",
        "tools/desktop_profile.py",
        "tools/verify",
        "tools/cargo-local",
        "tools/startup-pages.mjs",
    ]
    rows = git("ls-files", "-z", "--", *included).split(b"\0")
    h = hashlib.sha256()
    for row in sorted(filter(None, rows)):
        path = ROOT / os.fsdecode(row)
        if path.is_symlink() or not path.is_file():
            raise ValueError("Unverifiable trial input")
        h.update(row + b"\0" + bytes.fromhex(digest(path)))
    return h.hexdigest()


def verify_tree(env, target, engine):
    raw = subprocess.check_output(
        [
            "cargo",
            "tree",
            "--locked",
            "--offline",
            "-p",
            "violet-app",
            "--no-default-features",
            "--features",
            f"full,md-trial,md-{engine}",
            "--target",
            target,
            "--edges",
            "normal",
            "--prefix",
            "none",
        ],
        env=env,
        cwd=ROOT,
    )
    names = {r.split()[0] for r in raw.decode().splitlines() if r}
    external = {"pulldown-cmark", "comrak", "markdown", "markdown-it", "cmark", "markdown-rs"}
    present = names.intersection(external)
    if (engine == "native") != ("violet-markdown-native" in names) or present != (
        {"pulldown-cmark"} if engine == "reference" else set()
    ):
        raise ValueError("Unexpected Markdown runtime dependencies")
    return sorted(present)


def build(env, engine, host):
    target, filename = HOSTS[host]
    if host == "linux-x64":
        cmd = ["sh", "tools/verify", "packed"]
        binary = TARGET / "packed/release/violet"
    else:
        cmd = [
            sys.executable,
            "-B",
            "tools/windows/build.py",
            "--offline",
            "--target",
            target,
            "--edition",
            "full",
            "--trial",
            "--markdown",
            engine,
        ]
        binary = TARGET / "packed" / target / "release/violet.exe"
    print(f"Building {engine} on {host}", flush=True)
    subprocess.run(cmd, cwd=ROOT, env=dict(env, VIOLET_MARKDOWN=engine), check=True)
    smoke(binary, engine=engine, trial=True)
    if host == "windows-x64":
        from windows.package import verify_exe

        verify_exe(binary)
    return binary


def prepare(folder, binary, host, engine):
    from windows.package import notices

    target, name = HOSTS[host]
    folder.mkdir()
    destination = folder / name
    if host == "linux-x64":
        subprocess.run(
            ["objcopy", "--remove-section=.gnu_debuglink", binary, destination], check=True
        )
        destination.chmod(0o755)
    else:
        shutil.copy2(binary, destination)
    smoke(destination, engine=engine, trial=True)
    shutil.copyfile(ROOT / "LICENSE", folder / "LICENSE.txt")
    shutil.copyfile(ROOT / "assets/fonts/OFL.txt", folder / "Fonts-OFL.txt")
    shutil.copyfile(ROOT / "docs/typography.md", folder / "Example.md")
    notice = notices(target, engine)
    (folder / "ThirdPartyNotices.txt").write_text(notice, encoding="utf-8", newline="\n")
    text = f"""Strelitzia 0.3-dev · Markdown {engine} · Full
运行 {name}，打开 Example.md。设置、会话、模块与恢复稿存放在 violet-md-{engine}。
试用版会正常保存你主动修改的文件。建议用笔记副本做比较。
Run {name} and open Example.md. Settings, sessions, modules and recovery data use
violet-md-{engine}. Manual saves change the opened files. Test on copies.
The reference build uses pulldown-cmark. Only the native trial enables
windowed rich editing for local Markdown files over 20 MiB through 100 MiB.
This is an unsigned engineering trial. Verify the checksums before testing.
"""
    (folder / "README.txt").write_text(text, encoding="utf-8", newline="\n")
    return {
        "bytes": destination.stat().st_size,
        "sha256": digest(destination),
        "files": {p.name: digest(p) for p in sorted(folder.iterdir())},
    }


def check_host(directory, host, source=None):
    if directory.is_symlink() or not directory.is_dir():
        raise ValueError("No trial folder")
    info = json.loads((directory / "build.json").read_bytes())
    if info["host"] != host or source and info["source_sha256"] != source:
        raise ValueError("Trial source differs")
    seen = set()
    for engine in ENGINES:
        file = HOSTS[host][1]
        spec = info["engines"][engine]
        if spec["external_markdown"] != (["pulldown-cmark"] if engine == "reference" else []):
            raise ValueError("Unexpected trial engine")
        folder = directory / engine
        if set(spec["files"]) != set([file, *FILES]) or folder.is_symlink():
            raise ValueError("Trial files changed")
        for name, token in spec["files"].items():
            p = folder / name
            if p.is_symlink() or digest(p) != token:
                raise ValueError("Trial checksum mismatch")
        image = folder / file
        if spec["bytes"] != image.stat().st_size or spec["sha256"] != digest(image):
            raise ValueError("Image mismatch")
        with image.open("rb") as f:
            if f.read(2) != (b"MZ" if host == "windows-x64" else b"\x7fE"):
                raise ValueError("Wrong platform")
        seen.add(spec["sha256"])
    if len(seen) != 2:
        raise ValueError("Repeated executable")
    return info


def stage_host(base, host):
    if (host == "windows-x64") != (os.name == "nt") or platform.machine().lower() not in (
        "amd64",
        "x86_64",
    ):
        raise ValueError("Use the corresponding native x64 host")
    ensure_budget()
    if git(
        "status",
        "--porcelain",
        "--untracked-files=normal",
        "--",
        "crates",
        "modules",
        "assets",
        "tools",
        "Cargo.lock",
        "Cargo.toml",
    ):
        raise ValueError("Commit trial build inputs before staging")
    stamp = sources()
    commit = git("rev-parse", "HEAD").decode().strip()
    metadata = {"host": host, "commit": commit, "source_sha256": stamp, "engines": {}}
    target = HOSTS[host][0]
    env = environment()
    env.update(
        CARGO_TARGET_DIR=str(TARGET / "packed"),
        CARGO_INCREMENTAL="0",
        VIOLET_PUBLISH="0",
        VIOLET_LINK_ONLY="1",
        VIOLET_MD_TRIAL="1",
        VIOLET_EDITION="full",
        CARGO_PROFILE_RELEASE_LTO="thin",
        CARGO_PROFILE_RELEASE_OPT_LEVEL="s",
    )
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "VIOLET_MODULES", "VIOLET_MARKDOWN"):
        env.pop(key, None)
    # Notices also use the same verified registry and selected Rust toolchain.
    os.environ.update(env)
    metadata.update(
        compiler=subprocess.check_output(["rustc", "--version"], text=True).strip(),
        target=target,
        edition="full",
        lto="thin",
        opt_level="s",
    )
    dest = base / host
    base.mkdir(parents=True, exist_ok=True)
    if dest.exists():
        current = check_host(dest, host, stamp)
        print(f"Existing verified pair from {current['commit']}")
        return
    with tempfile.TemporaryDirectory(dir=base) as work:
        directory = Path(work) / host
        directory.mkdir()
        for engine in ENGINES:
            graph = verify_tree(env, target, engine)
            binary = build(env, engine, host)
            metadata["engines"][engine] = dict(
                prepare(directory / engine, binary, host, engine), external_markdown=graph
            )
            ensure_budget()
        if sources() != stamp or git("rev-parse", "HEAD").decode().strip() != commit:
            raise ValueError("Changed source during build")
        save_report(directory / "build.json", metadata)
        check_host(directory, host, stamp)
        directory.rename(dest)
    print(json.dumps({k: v["bytes"] for k, v in metadata["engines"].items()}))


def import_windows(archive, expected, base=TRIAL):
    """Unpack only an Actions ZIP with a verified external digest, exact file set and matching build inputs."""
    import zipfile

    if not expected or digest(archive) != expected.removeprefix("sha256:").lower():
        raise ValueError("Windows ZIP does not match the Actions digest")
    host = "windows-x64"
    names = {"build.json"} | {f"{k}/{name}" for k in ENGINES for name in (*FILES, HOSTS[host][1])}
    base.mkdir(parents=True, exist_ok=True)
    dest = base / host
    source = sources()
    with zipfile.ZipFile(archive) as zipdata, tempfile.TemporaryDirectory(dir=base) as work:
        items = [f for f in zipdata.infolist() if not f.is_dir()]
        if set(f.filename for f in items) != names or len(items) != len(names):
            raise ValueError("Unexpected trial archive paths")
        if sum(f.file_size for f in items) > 160 << 20:
            raise ValueError("Unexpected trial archive size")
        unpacked = Path(work) / host
        for entry in items:
            p = unpacked / entry.filename
            p.parent.mkdir(parents=True, exist_ok=True)
            with zipdata.open(entry) as src, p.open("xb") as out:
                shutil.copyfileobj(src, out, 1 << 20)
        info = check_host(unpacked, host, source)
        if dest.exists():
            if check_host(dest, host, source) != info:
                raise ValueError("Different Windows pair already staged")
        else:
            unpacked.rename(dest)
    print("Verified Windows x64 pair", info["commit"], source)
    return info
