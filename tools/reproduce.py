"""Rebuild a trusted Strelitzia release in a new private Linux checkout.

Use the same compiler, cached crates and native tools as the release. The
reference directory supplies release digests, Windows ZIPs for cross builds,
and only for trained editions, both Linux startup profiles.
No reference binary or Cargo target tree is copied into the build area.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import hashlib
import zipfile
from pathlib import Path

from build_layout import checksum, local

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["workspace"][
    "package"
]["version"]
STEM = f"Strelitzia-{VERSION}"
GENERATORS = {"crates", "modules", "assets", "tools", "Cargo.toml", "Cargo.lock"}
INPUTS = {
    "training.json",
    "startup.order",
    "startup.pages",
    "data-pages.json",
    "images.json",
}
GNU = "x86_64-pc-windows-gnu"


def verify(file, expected):
    if (
        file.is_symlink()
        or not file.is_file()
        or file.stat().st_size != expected["bytes"]
        or checksum(file) != expected["sha256"]
    ):
        raise ValueError(f"File does not match release record: {file.name}")


def checkout(directory, manifest):
    # Compile the current trusted sources only, never scripts extracted from
    # an arbitrary archive. Check the bytes before copying and after copying.
    for name, record in manifest["source"].items():
        if name.split("/")[0] not in GENERATORS and not name.startswith(("docs/example/", "docs/data/", "docs/traces/")):
            continue
        source = ROOT / name
        if local(ROOT, source) != name:
            raise ValueError("Non-canonical source member")
        verify(source, record)
        target = directory / name
        target.parent.mkdir(parents=True, exist_ok=True)
        with source.open("rb") as src, target.open("xb") as dest:
            shutil.copyfileobj(src, dest)
        if source.stat().st_mode & 0o111:
            target.chmod(0o755)
        verify(target, record)
    (directory / ".violet-replay").touch(exist_ok=False)


def profiles(directory, reference, manifest):
    archive = reference / (STEM + "-startup.tar.gz")
    verify(archive, manifest["files"][archive.name])
    expected = {
        f"profiles/{edition}/{file}" for edition in ("full", "lite") for file in INPUTS
    }
    with tarfile.open(archive, "r:gz") as src:
        for entry in src:
            if not entry.isfile() or not entry.name.startswith(STEM + "/"):
                raise ValueError("Invalid training record")
            relative = entry.name.removeprefix(STEM + "/")
            if relative not in expected or entry.size > 32 << 20:
                raise ValueError("Unexpected or duplicate startup input")
            expected.remove(relative)
            copy = directory / relative
            copy.parent.mkdir(parents=True, exist_ok=True)
            with src.extractfile(entry) as stream, copy.open("xb") as output:
                shutil.copyfileobj(stream, output)
            verify(copy, manifest["profiles"][relative])
    if expected:
        raise ValueError("Incomplete startup input")


def environment(directory, platform, layout):
    env = {k: v for k, v in os.environ.items() if not k.startswith("VIOLET_")}
    target = directory / layout[platform]["target"]
    if local(directory, target) != layout[platform]["target"]:
        raise ValueError("Invalid build path")
    env["CARGO_TARGET_DIR"] = str(target)
    home = ROOT / "target/cargo-home"
    env["CARGO_HOME"] = str(
        Path(
            env.get("CARGO_HOME", home if home.is_dir() else Path.home() / ".cargo")
        ).resolve()
    )
    env["LIBRARY_PATH"] = os.pathsep.join(
        filter(None, [str(ROOT / "target/native"), env.get("LIBRARY_PATH")])
    )
    env["CARGO_NET_OFFLINE"] = "true"
    if platform == "windows":
        env.setdefault("CARGO_PROFILE_RELEASE_STRIP", "symbols")
    for name in ("CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"):
        env.pop(name, None)
    return env


def run(directory, env, *command):
    subprocess.run(command, cwd=directory, env=env, check=True)


def build(directory, platform, reference, manifest, layout, selected):
    env = environment(directory, platform, layout)
    target = Path(env["CARGO_TARGET_DIR"])
    if target.exists():
        raise FileExistsError("Target must start empty")
    if platform == "linux" and manifest.get("profiles"):
        profiles(directory, reference, manifest)
    run(directory, env, sys.executable, "-B", "tools/build_layout.py", platform)
    expected = manifest["files"]
    out = directory / "checked"
    out.mkdir()
    for edition in selected:
        suffix = "-lite" if edition == "lite" else ""
        base = f"{STEM}-{platform}-x64{suffix}"
        if platform == "linux":
            env.update(VIOLET_PUBLISH="0", VIOLET_LINK_ONLY="1", VIOLET_EDITION=edition)
            if manifest.get("profiles"):
                profile = directory / "profiles" / edition
                order = json.loads((profile / "training.json").read_bytes())
                if order["edition"] != edition:
                    raise ValueError("Unexpected edition in startup metadata")
                env["VIOLET_EXPECT_TEXT"] = order["sha256"]["text"]
                run(directory, env, "sh", "tools/verify", "profiled", profile)
            else:
                run(directory, env, "sh", "tools/verify", "packed")
            binary = target / "release" / "violet"
            result = out / base
            run(
                directory,
                env,
                "objcopy",
                "--remove-section=.gnu_debuglink",
                binary,
                result,
            )
            record = expected[base]
        else:
            run(
                directory,
                env,
                sys.executable,
                "-B",
                "tools/windows/build.py",
                "--offline",
                "--edition",
                edition,
                "--target",
                GNU,
            )
            binary = target / GNU / "release/violet.exe"
            result = out / (base + ".exe")
            shutil.copyfile(binary, result)
            archive = reference / (base + ".zip")
            verify(archive, expected[archive.name])
            with zipfile.ZipFile(archive) as bundle:
                data = bundle.read("Strelitzia/Violet.exe")
                record = {"sha256": hashlib.sha256(data).hexdigest(), "bytes": len(data)}
        print(result.name, checksum(result), flush=True)
        verify(result, record)
        if edition == "lite":
            for k in ("trajectory", "ssh"):
                module = out / (base + "-" + k + ".vmod")
                shutil.copyfile(binary.parent / "modules" / (k + ".vmod"), module)
                print(module.name, checksum(module), flush=True)
                verify(module, expected[module.name])
    return out


def main(args):
    if not sys.platform.startswith("linux"):
        raise SystemExit("Use the recorded Linux build or Windows GNU cross toolchain")
    reference = args.reference.resolve(strict=True)
    manifest_path = reference / (STEM + "-manifest.json")
    with (reference / (STEM + "-SHA256SUMS.txt")).open(encoding="utf-8") as sums:
        entries = [line.strip().split(maxsplit=1) for line in sums]
    (digest,) = [sha for sha, name in entries if name == manifest_path.name]
    if checksum(manifest_path) != digest:
        raise ValueError("Corrupt release manifest")
    manifest = json.loads(manifest_path.read_bytes())
    layout = json.loads((ROOT / "tools/release-layout.json").read_bytes())
    if layout["version"] != VERSION or manifest["version"] != VERSION:
        raise ValueError("Mismatched release version")
    if args.out is not None and (args.out.exists() or args.out.is_symlink()):
        raise FileExistsError("Choose a new output directory")
    for tool, flags in [("rustc", ["-Vv"]), ("cargo", ["-V"])]:
        got = subprocess.check_output([tool, *flags], text=True).strip()
        if got != manifest["toolchain"][tool]:
            raise ValueError(f"Need release version of {tool}")
    selected = ("full", "lite") if args.edition == "both" else (args.edition,)
    with tempfile.TemporaryDirectory(prefix="violet-replay-", dir=args.scratch) as temp:
        directory = Path(temp).resolve()
        print("Fresh build directory", directory, flush=True)
        checkout(directory, manifest)
        files = build(directory, args.platform, reference, manifest, layout, selected)
        if args.out is not None:
            shutil.copytree(files, args.out)
            for file in files.iterdir():
                if checksum(file) != checksum(args.out / file.name):
                    raise ValueError("Output copy mismatch")
        print(
            "Verified matching build products", len(list(files.iterdir())), flush=True
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=["linux", "windows"])
    parser.add_argument("--edition", choices=["full", "lite", "both"], default="both")
    parser.add_argument("--reference", type=Path, default=ROOT / "dist")
    parser.add_argument(
        "--scratch", type=Path, help="Existing scratch parent for the temporary build"
    )
    parser.add_argument(
        "--out",
        type=Path,
        help="Optional new directory for verified programs and modules",
    )
    main(parser.parse_args())
