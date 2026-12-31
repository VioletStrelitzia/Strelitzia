"""Create a restorable Strelitzia source tree without relying on historical build output."""

import argparse
import json
import os
import subprocess
import tarfile
import tempfile
import zipfile
from gzip import GzipFile
from hashlib import sha256
from pathlib import Path

from release_id import ROOT, STEM, VERSION

SOURCES = [
    "Cargo.toml",
    "Cargo.lock",
    ".gitignore",
    ".gitattributes",
    ".hygiene.json",
    ".github",
    "README.md",
    "LICENSE",
    "SOURCE.md",
    "THIRD_PARTY_NOTICES.md",
    "README.zh-CN.md",
    "MANUAL.zh-CN.md",
    "CONTRIBUTING.md",
    "SECURITY.md",
    "DISTRIBUTION.md",
    "CHANGELOG.md",
    "crates",
    "modules",
    "assets",
    "tools",
    "benchmarks",
    "docs",
]
PROFILE_FILES = ["startup.order", "startup.pages", "data-pages.json", "images.json"]


def stamp(path):
    with path.open("rb") as f:
        digest = sha256()
        while data := f.read(1 << 20):
            digest.update(data)
    return {"sha256": digest.hexdigest(), "bytes": path.stat().st_size}


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def sources():
    from lab.knowledge import approved
    approved()
    # Only reviewed, committed input is eligible for a new public source package.
    # Historical local baselines are verified against their own immutable manifests.
    if command("git", "status", "--porcelain", "-uall", "--", *SOURCES):
        raise ValueError("Unreviewed files under source roots. Verify and commit the intended inputs first.")
    listed = subprocess.check_output(
        [
            "git",
            "ls-files",
            "--cached",

            "-z",
            "--",
            *SOURCES,
        ],
        cwd=ROOT,
    )
    files = {}
    for raw in sorted(set(listed.split(b"\0")) - {b""}):
        rel = os.fsdecode(raw)
        p = ROOT / rel
        if p.is_symlink() or p.resolve() != p:
            raise ValueError(f"Symlink in source tree: {rel}")
        if not p.exists():  # tracked file removed in the working tree
            continue
        if not p.is_file() or rel.split("/")[0] not in SOURCES:
            raise ValueError(f"Unexpected source {rel}")
        files[rel] = p
    for required in SOURCES:
        if not any(name.split("/")[0] == required for name in files):
            raise ValueError(f"Missing source {required}")
    return files


def archive(dest, files):
    recorded = {name: stamp(p) for name, p in files.items()}
    with (
        dest.open("xb") as raw,
        GzipFile(filename="", mode="wb", fileobj=raw, mtime=0) as gz,
        tarfile.open(fileobj=gz, mode="w") as tar,
    ):
        for name, p in files.items():
            item = tar.gettarinfo(str(p), arcname=f"{STEM}/{name}")
            item.uid = item.gid = item.mtime = 0
            item.uname = item.gname = ""
            item.mode = 0o755 if item.mode & 0o111 else 0o644
            with p.open("rb") as src:
                tar.addfile(item, src)
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        with tarfile.open(dest, mode="r:gz") as tar:
            tar.extractall(tmp, filter="data")
        base = Path(tmp) / STEM
        restored = {
            p.relative_to(base).as_posix(): stamp(p)
            for p in base.rglob("*")
            if p.is_file()
        }
        if recorded != restored:
            raise ValueError("Archive verification failed")
    return recorded


def runner_bundle(stage, files):
    """Offer the same small language packages separately for both platforms."""
    modules = {
        Path(name).name: path
        for name, path in files.items()
        if name.startswith("crates/violet-modules/runners/") and name.endswith(".vmod")
    }
    if not modules:
        return
    if "LICENSE" in files:
        modules["LICENSE.txt"] = files["LICENSE"]
    dest = stage / (STEM + "-runners.zip")
    with zipfile.ZipFile(dest, "x") as bundle:
        for name, path in sorted(modules.items()):
            item = zipfile.ZipInfo("runners/" + name)
            item.external_attr = 0o100644 << 16
            bundle.writestr(item, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(dest) as bundle:
        if any(bundle.read("runners/" + name) != path.read_bytes() for name, path in modules.items()):
            raise ValueError("Language package verification failed")


def build(out, profiles, extra):
    out.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=out) as tmp:
        stage = Path(tmp)
        files = sources()
        sources_manifest = archive(stage / (STEM + "-source.tar.gz"), files)
        runner_bundle(stage, files)
        report = {
            "version": VERSION,
            "source": sources_manifest,
            "git_parent": command("git", "rev-parse", "HEAD"),
            "dirty": bool(command("git", "status", "--porcelain", "--", *SOURCES)),
            "toolchain": {
                name: command(name, *args)
                for name, args in [
                    ("rustc", ["-vV"]),
                    ("cargo", ["-V"]),
                    ("node", ["--version"]),
                    ("python3", ["--version"]),
                ]
            },
        }
        if profiles:
            files = {}
            for edition, directory in zip(("full", "lite"), profiles, strict=True):
                for name in PROFILE_FILES:
                    p = directory / name
                    if p.is_symlink() or not p.is_file():
                        raise ValueError(f"Missing {edition} {name}")
                    files[f"profiles/{edition}/{name}"] = p
                training = directory / "training.json"
                if training.exists():
                    if training.is_symlink() or not training.is_file():
                        raise ValueError("Expected a regular profile record")
                    row = json.loads(training.read_bytes())
                    ordered = json.loads((directory / "images.json").read_bytes())[
                        "current"
                    ]
                    if (
                        row["edition"] != edition
                        or row["sha256"]["ordered"] != ordered["sha256"]
                    ):
                        raise ValueError(f"Stale {edition} training metadata")
                    fingerprint = row["sha256"].get("published")
                    suffix = "-lite" if edition == "lite" else ""
                    for name in ("violet" + suffix, STEM + "-linux-x64" + suffix):
                        if (out / name).is_file() and stamp(out / name)[
                            "sha256"
                        ] != fingerprint:
                            raise ValueError(f"Wrong training metadata for {name}")
                    files[f"profiles/{edition}/training.json"] = training
            report["profiles"] = archive(stage / (STEM + "-startup.tar.gz"), files)
        packages = []
        for f in sorted(out.glob(STEM + "-*-x64*")):
            if f.is_file() and not f.is_symlink():
                packages.append(f)
        for f in extra:
            if not f.is_file() or f.parent.resolve() != out.resolve() or f.is_symlink():
                raise ValueError("Can only include a file in the output directory")
            if f not in packages:
                packages.append(f)
        report["files"] = {
            p.name: stamp(p) for p in [*packages, *sorted(stage.iterdir())]
        }
        manifest = stage / (STEM + "-manifest.json")
        manifest.write_text(
            json.dumps(report, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )
        sums = stage / (STEM + "-SHA256SUMS.txt")
        entries = {**report["files"], manifest.name: stamp(manifest)}
        sums.write_text(
            "".join(f"{v['sha256']}  {k}\n" for k, v in sorted(entries.items())),
            encoding="utf-8",
        )
        for f in stage.iterdir():
            if (out / f.name).exists():
                raise FileExistsError(out / f.name)
        for f in stage.iterdir():
            f.rename(out / f.name)
        print(
            len(sources_manifest),
            "verified source files,",
            len(entries),
            "manifest entries",
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    parser.add_argument("--profiles", type=Path, nargs=2, metavar=("FULL", "LITE"))
    parser.add_argument("--include", type=Path, action="append", default=[])
    opt = parser.parse_args()
    build(opt.out, opt.profiles, opt.include)
