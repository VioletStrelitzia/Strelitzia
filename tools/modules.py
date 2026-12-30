"""Stage exact extension bytes before compiling the Lite host on either OS."""

import json
import os
import subprocess
import sys
import tempfile
from hashlib import sha256
from pathlib import Path

NAMES = ("trajectory", "ssh")


def stage(directory: Path, windows: bool):
    dest = directory / "modules"
    dest.mkdir(exist_ok=True)
    report = {}
    for name in NAMES:
        filename = f"violet_{name}.dll" if windows else f"libviolet_{name}.so"
        src = directory / filename
        target = dest / (name + ".vmod")
        with tempfile.TemporaryDirectory(dir=dest) as tmp:
            staged = Path(tmp) / "next"
            if windows:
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
