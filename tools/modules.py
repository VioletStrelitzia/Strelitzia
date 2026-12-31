"""Stage exact extension bytes before compiling the Lite host on either OS."""

import json
import os
import subprocess
import sys
import tempfile
from hashlib import sha256
from pathlib import Path

NAMES = ("trajectory", "ssh")

# Reuse only the exact official v0.2.7 modules for its visual repack.
# Fresh builds without the opt-in directory still build their own modules.
REPACK_SHA256 = {
    "Strelitzia-0.2.7-linux-x64-lite-ssh.vmod": "d993a8ff91555ef94a0c4ed4d2a15669203b8d569fe8a1b8962744b81332c239",
    "Strelitzia-0.2.7-linux-x64-lite-trajectory.vmod": "89ab264a4ea08fb760be516a0b67ef058e24672697681d3657fa358cddf50f6c",
    "Strelitzia-0.2.7-windows-x64-lite-ssh.vmod": "44d8f66ee934946cdf83953ff6cb25ce2d7616f899bb2fed82cd5d79ed579175",
    "Strelitzia-0.2.7-windows-x64-lite-trajectory.vmod": "c41c04b87a69fced77da219fe15f262f30ba80359f843a830af74db054188fa7"
}


def stage(directory: Path, windows: bool):
    dest = directory / "modules"
    dest.mkdir(exist_ok=True)
    report = {}
    original = os.getenv("VIOLET_REPACK_MODULES")
    if original:
        from release_id import ORIGINAL, STEM
        if STEM != "Strelitzia-0.2.7-r2":
            raise ValueError("No matching module pins for this repack")
        platform = "windows" if windows else "linux"
    for name in NAMES:
        filename = f"violet_{name}.dll" if windows else f"libviolet_{name}.so"
        src = directory / filename
        target = dest / (name + ".vmod")
        with tempfile.TemporaryDirectory(dir=dest) as tmp:
            staged = Path(tmp) / "next"
            if original:
                package = f"{ORIGINAL}-{platform}-x64-lite-{name}.vmod"
                payload = (Path(original) / package).read_bytes()
                if sha256(payload).hexdigest() != REPACK_SHA256[package]:
                    raise ValueError(f"Unexpected original module: {package}")
                staged.write_bytes(payload)
            elif windows:
                staged.write_bytes(src.read_bytes())
            else:
                subprocess.run(["strip", "--strip-unneeded", "-o", staged, src], check=True)
            data = staged.read_bytes()
            if not data.startswith(b"MZ" if windows else b"\x7fELF") or len(data) > 32 << 20:
                raise ValueError(f"Invalid {name} module")
            for p in [Path.cwd(), Path.home()]:
                if len(str(p)) > 5 and os.fsencode(p) in data:
                    raise ValueError(f"Build path leaked in {name}")
            if not target.exists() or target.read_bytes() != data:
                staged.replace(target)
            report[name] = {"bytes": len(data), "sha256": sha256(data).hexdigest()}
    (dest / "manifest.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    return dest.resolve()


if __name__ == "__main__":
    print(stage(Path(sys.argv[1]), False))
