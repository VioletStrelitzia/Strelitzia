"""Publish the stable single-file entry points and versioned Linux archives."""

import argparse
import json
import os
import shutil
import subprocess
import tarfile
import tempfile
from hashlib import sha256
from pathlib import Path

from release_id import ROOT, VERSION, STEM as PACKAGE_STEM
from windows.package import SAMPLES, notices

STEM = PACKAGE_STEM + "-linux-x64"


def check_binary(file, edition):
    label = subprocess.check_output([file, "--version"], text=True).strip()
    if label != f"Strelitzia {VERSION} {edition}":
        raise ValueError(f"Expected a {VERSION} {edition} binary")
    payload = file.read_bytes()
    if payload[:6] != b"\x7fELF\x02\x01" or int.from_bytes(payload[18:20], "little") != 62:
        raise ValueError("Expected an x86-64 GNU/Linux executable")
    if any(os.fsencode(s) in payload for s in (str(ROOT) + "/", str(Path.home()) + "/")):
        raise ValueError("Build path in binary")
    if subprocess.check_output([file, "--font-license"]) != (ROOT / "assets/fonts/OFL.txt").read_bytes():
        raise ValueError("Incorrect font license")


def dates(info):
    info.uid = info.gid = info.mtime = 0
    info.uname = info.gname = ""
    # Local source permissions vary: the unpacked license and examples
    # should also be readable in a shared, read-only application directory.
    info.mode = 0o755 if info.name in ("Strelitzia/violet", "Strelitzia/install-desktop.sh") else 0o644
    return info


def package(dest):
    # Match tools/cargo-local when resolving the offline license inventory.
    # A fresh checkout without this local toolchain uses Cargo from PATH.
    compiler = ROOT / "target/toolchains/toolchains/stable-x86_64-unknown-linux-gnu/bin"
    if (compiler / "rustc").is_file():
        os.environ["PATH"] = str(compiler) + os.pathsep + os.environ.get("PATH", "")
    cache = ROOT / "target/cargo-home"
    if (cache / "registry").is_dir():
        os.environ["CARGO_HOME"] = str(cache)
    paths = []
    with tempfile.TemporaryDirectory(dir=dest) as scratch:
        tmp = Path(scratch)
        note = tmp / (STEM + "-ThirdPartyNotices.txt")
        note.write_text(notices("x86_64-unknown-linux-gnu") + "\n", encoding="utf-8")
        names = [note.name]
        for edition in ("Full", "Lite"):
            suffix = "" if edition == "Full" else "-lite"
            file = dest / ("violet" + suffix)
            check_binary(file, edition)
            os.link(file, tmp / (STEM + suffix))
            names.append(STEM + suffix)
            archive = tmp / (STEM + suffix + ".tar.xz")
            with tarfile.open(archive, "x:xz", preset=6) as bundle:
                for source, name in [
                    (file, "violet"),
                    (ROOT / "assets/violet.svg", "violet.svg"),
                    (ROOT / "tools/install-desktop.sh", "install-desktop.sh"),
                    (note, "ThirdPartyNotices.txt"),
                    (ROOT / "assets/fonts/OFL.txt", "Fonts-OFL.txt"),
                    (ROOT / "LICENSE", "LICENSE.txt"),
                    (ROOT / "tools/linux.txt", "README.txt"),
                ]:
                    bundle.add(source, arcname="Strelitzia/" + name, filter=dates)
                for sample in [*SAMPLES, "traces/rollout.jsonl"]:
                    bundle.add(
                        ROOT / "docs" / sample,
                        arcname="Strelitzia/Examples/" + Path(sample).name,
                        filter=dates,
                    )
            with tarfile.open(archive, "r:xz") as bundle:
                if bundle.extractfile("Strelitzia/violet").read() != file.read_bytes():
                    raise ValueError("Mismatched executable in archive")
                members = bundle.getmembers()
                if len(members) != len(SAMPLES) + 8 or any(
                    not entry.isfile()
                    or entry.mode != (0o755 if entry.name in ("Strelitzia/violet", "Strelitzia/install-desktop.sh") else 0o644)
                    for entry in members
                ):
                    raise ValueError("Unexpected Linux archive contents or permissions")
            names.append(archive.name)
        for kind in ("trajectory", "ssh"):
            path = tmp / f"{STEM}-lite-{kind}.vmod"
            shutil.copyfile(dest / "modules" / (kind + ".vmod"), path)
            env = dict(os.environ, XDG_STATE_HOME=str(tmp / "state"))
            subprocess.run([dest / "violet-lite", "--install-module", kind, path], check=True, env=env)
            names.append(path.name)
        for name in names:
            f = tmp / name
            paths.append(
                {"file": name, "bytes": f.stat().st_size, "sha256": sha256(f.read_bytes()).hexdigest()}
            )
        sums = tmp / (STEM + "-SHA256SUMS.txt")
        sums.write_text("".join(p["sha256"] + "  " + p["file"] + "\n" for p in paths), encoding="ascii")
        for name in [*names, sums.name]:
            (tmp / name).replace(dest / name)
        print(json.dumps(paths, indent=2))


if __name__ == "__main__":
    args = argparse.ArgumentParser()
    args.add_argument("--dist", type=Path, default=ROOT / "dist")
    package(args.parse_args().dist.resolve())
