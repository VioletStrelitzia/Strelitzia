"""Record both active patched dependency sets before releasing Cargo caches."""

import argparse
import json
import tomllib
from pathlib import Path

from build_layout import checksum, describe

ROOT = Path(__file__).resolve().parent.parent


def record(root, target, config):
    root = root.resolve(strict=True)
    target = target.resolve()
    config = config.resolve(strict=True)
    if not config.is_relative_to(root / "target") or config.name != "config.toml":
        raise ValueError(
            "Expected the generated config used by Cargo for this checkout"
        )
    result = describe(root, target, config)
    if checksum(ROOT / "Cargo.lock") != result["cargo_lock"]:
        raise ValueError("Cargo.lock changed between the checkout and the release")
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for os in ["linux", "windows"]:
        p.add_argument(f"--{os}-root", type=Path, default=ROOT)
        p.add_argument(f"--{os}-target", type=Path, required=True)
        p.add_argument(f"--{os}-config", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    args = p.parse_args()
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["workspace"][
        "package"
    ]["version"]
    config = {
        "version": version,
        "linux": record(args.linux_root, args.linux_target, args.linux_config),
        "windows": record(args.windows_root, args.windows_target, args.windows_config),
    }
    for os, backend in [
        ("linux", "gpui_platform_linux"),
        ("windows", "gpui_platform_windows"),
    ]:
        if not {backend, "ropey", "tree-sitter"} <= config[os]["patches"].keys():
            raise ValueError(f"Missing final dependency overrides for {os}")
    with args.out.open("x", encoding="utf-8") as stream:
        json.dump(config, stream, sort_keys=True, indent=2)
        stream.write("\n")


if __name__ == "__main__":
    main()
