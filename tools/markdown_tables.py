"""Generate lookup data only. Python 3.14, Unicode 16.0, HTML named references."""

import hashlib
import html.entities
from pathlib import Path
import struct
import sys
import unicodedata

ROOT = Path(__file__).resolve().parents[1] / "crates/violet-markdown-native/tables"


def tables():
    if unicodedata.unidata_version != "16.0.0":
        raise ValueError("Generate with Unicode 16.0.0 (Python 3.14)")
    names = sorted((k[:-1], v) for k, v in html.entities.html5.items() if k.endswith(";"))
    assert len(names) == 2125
    values = bytearray()
    offsets = bytearray()
    for k, v in names:
        offsets.extend(struct.pack("<H", len(values)))
        values.extend((k + "\0" + v).encode())
    offsets.extend(struct.pack("<H", len(values)))
    ranges = bytearray()
    inside = False
    for cp in range(128, 0x110000):
        punct = unicodedata.category(chr(cp))[0] in "PS"
        if punct != inside:
            ranges.extend(struct.pack("<I", cp))
            inside = punct
    return {"names.bin": offsets + values, "punct.bin": ranges}


if __name__ == "__main__":
    for file, data in tables().items():
        path = ROOT / file
        if "--write" in sys.argv:
            ROOT.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        if path.read_bytes() != data:
            raise ValueError("Stale " + file)
        print(file, len(data), hashlib.sha256(data).hexdigest())
