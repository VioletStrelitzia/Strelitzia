"""Build the Windows host from the workspace lock and two verified GPUI archives."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
BACKENDS = ("gpui_platform_windows", "gpui_renderer_d3d11")
GNU = "x86_64-pc-windows-gnu"
MSVC = "x86_64-pc-windows-msvc"


def prepare(target_dir, registry):
    """Apply the platform changes away from the registry and the Linux build."""
    # Git for Windows may have checked out both files with CRLF.
    lock = (ROOT / "Cargo.lock").read_bytes().replace(b"\r\n", b"\n")
    patch = (HERE / "gpui.patch").read_bytes().replace(b"\r\n", b"\n")
    cache = target_dir / "violet-windows"
    cache.mkdir(parents=True, exist_ok=True)
    key = hashlib.sha256(lock + patch + Path(__file__).read_bytes() + bytes(cache)).hexdigest()[:20]
    root = cache / key
    config = root / "config.toml"
    if config.is_file():
        return config
    packages = tomllib.loads(lock.decode())["package"]
    with tempfile.TemporaryDirectory(dir=cache) as scratch:
        stage = Path(scratch)
        options = ["[resolver]", f"lockfile-path = {json.dumps(str(root / 'Cargo.lock'))}",
                   "[patch.crates-io]"]
        for name in BACKENDS:
            pkg, = (p for p in packages if p["name"] == name)
            folder = f"{name}-{pkg['version']}"
            archive = next((p for p in registry.glob(f"*/{folder}.crate")
                            if hashlib.sha256(p.read_bytes()).hexdigest() == pkg["checksum"]), None)
            if archive is None:
                raise SystemExit(f"Missing verified Rust package {folder}")
            with tarfile.open(archive) as source:
                source.extractall(stage, filter="data")
            (stage / folder).rename(stage / name)
            options.append(f"{name}.path = {json.dumps(str(root / name))}")
            record = "".join(f'{k} = "{pkg[k]}"\n' for k in ("name", "version", "source", "checksum"))
            if lock.count(record.encode()) != 1:
                raise SystemExit(f"Unexpected lock entry for {name}")
            lock = lock.replace(record.encode(), record.split("source = ")[0].encode())
        env = dict(os.environ, GIT_CEILING_DIRECTORIES=str(cache))
        subprocess.run(["git", "apply", "--whitespace=nowarn"], input=patch,
                       check=True, cwd=stage, env=env)
        for pkg in (*BACKENDS, "violet-app"):
            options += [f"[profile.release.package.{pkg}]", 'opt-level = "s"', "codegen-units = 8"]
        (stage / "Cargo.lock").write_bytes(lock)
        (stage / "config.toml").write_text("\n".join(options) + "\n", encoding="utf-8")
        try:
            stage.rename(root)
        except OSError:
            if not config.is_file():
                raise
    return config


def validate_shaders():
    path = os.environ.get("GPUI_SHADERS_DIR")
    if not path:
        if os.name != "nt":
            raise SystemExit("Cross builds require GPUI_SHADERS_DIR. See docs/windows.md")
        return
    directory = Path(path).resolve()
    os.environ["GPUI_SHADERS_DIR"] = str(directory)
    for name in ("quad", "opaque_quad", "shadow", "path_tile", "underline",
                 "monochrome_sprite", "subpixel_sprite", "polychrome_sprite"):
        for stage in ("vs", "ps"):
            binary = directory / f"{name}_{stage}.cso"
            if not binary.is_file() or not binary.read_bytes().startswith(b"DXBC"):
                raise SystemExit(f"Missing or invalid D3D11 shader: {binary}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=(GNU, MSVC), default=MSVC if os.name == "nt" else GNU)
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--tests", action="store_true", help="Run native tests or cross-build test binaries")
    parser.add_argument("--package", action="store_true", help="Build the ZIP and per-user installer")
    parser.add_argument("--out", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    out = args.out.resolve()
    os.chdir(ROOT)
    validate_shaders()
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    registry = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    flags = ["--locked", "--target", args.target]
    if args.offline:
        flags.append("--offline")
    subprocess.run(["cargo", "fetch", *flags], check=True)
    config = prepare(target_dir, registry)
    # Encode individual flags so paths with spaces (notably Windows user
    # profiles) stay intact. Do not ship the build user's absolute paths.
    key = "CARGO_TARGET_" + args.target.upper().replace("-", "_") + "_RUSTFLAGS"
    encoded = os.environ.get("CARGO_ENCODED_RUSTFLAGS")
    rustflags = (encoded.split("\x1f") if encoded else
                 os.environ.get("RUSTFLAGS", os.environ.get(key, "")).split())
    rustflags += ["-Cstrip=symbols", f"--remap-path-prefix={ROOT}=violet",
                  f"--remap-path-prefix={registry.parent}=registry",
                  f"--remap-path-prefix={target_dir}=target"]
    if target_dir.is_relative_to(ROOT):
        rustflags.append(f"--remap-path-prefix={target_dir.relative_to(ROOT)}=target")
    if args.target == GNU:
        rustflags += ["-Clink-arg=-static", "-Clink-arg=-Wl,--no-insert-timestamp,-s"]
        for var in ("CFLAGS_x86_64_pc_windows_gnu", "CXXFLAGS_x86_64_pc_windows_gnu"):
            os.environ[var] = (os.environ.get(var, "") + f' "-ffile-prefix-map={registry.parent}=registry"').strip()
        os.environ["CC_SHELL_ESCAPED_FLAGS"] = "1"
    else:
        rustflags += ["-Ctarget-feature=+crt-static"]
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(rustflags)
    cargo = ["cargo", "--config", str(config)]
    if args.tests:
        compile_only = [] if os.name == "nt" else ["--no-run"]
        subprocess.run([*cargo, "test", "--workspace", "--release", *compile_only, *flags], check=True)
    subprocess.run([*cargo, "build", "-p", "violet-app", "--bin", "violet", "--release", *flags],
                   check=True)
    binary = target_dir / args.target / "release/violet.exe"
    print(f"Executable: {binary}", flush=True)
    if args.package:
        from package import publish
        publish(binary, args.target, out)


if __name__ == "__main__":
    main()
