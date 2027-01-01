"""Verify or regenerate the two native text tables from pinned UCD 18 inputs.

No build script, network access or host Unicode database is required by Rust.
"""

import argparse
import hashlib
import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORE = ROOT / "crates/violet-core"
MD = ROOT / "crates/violet-markdown-native"
URL = "https://www.unicode.org/Public/18.0.0/ucd/"
INPUTS = {
    "CaseFolding.txt": "a004797658a457bec4dc11683e39f69249ea3b595b752dbea6721c4c9f587b0d",
    "auxiliary/GraphemeBreakProperty.txt": "0839dcb79e4ac639ecd538b1abf7c9d22e3f9dd265b7e182d33627aa4d75b45a",
    "auxiliary/GraphemeBreakTest.txt": "b0cf047ee94485bbdc846de2b902f5f8a815f6b674f9d04223cddadd91c9df31",
    "emoji/emoji-data.txt": "80d00f8e616a0ef27fd6b8de3b758c06383b5d917e2977709578e68baf733bf1",
    "DerivedCoreProperties.txt": "09c928886a178fcafd93c29e4bd59073a058e5a100b716d425cb563ab50f68c9",
}


def sources(directory, fetch):
    result = {}
    for key, sha in INPUTS.items():
        file = directory / Path(key).name
        if fetch and not file.exists():
            from urllib.request import urlopen

            with urlopen(URL + key, timeout=16) as body:
                data = body.read(2 << 20)
            if hashlib.sha256(data).hexdigest() != sha:
                raise ValueError(f"Unexpected upstream digest for {key}")
            file.parent.mkdir(parents=True, exist_ok=True)
            with file.open("xb") as f:
                f.write(data)
        raw = file.read_bytes()
        if hashlib.sha256(raw).hexdigest() != sha:
            raise ValueError(f"Unverified Unicode input {file.name}")
        result[file.name] = [
            s
            for row in raw.decode().splitlines()
            if (s := row.partition("#")[0].strip())
        ]
    return result


def case_data(data):
    mappings = {}
    for s in data["CaseFolding.txt"]:
        key, status, value, _ = map(str.strip, s.split(";"))
        if status in ("C", "F"):
            mappings[int(key, 16)] = tuple(int(c, 16) for c in value.split())
    rows = sorted(mappings.items())
    # Independent full expansion for tests. The digest also matches the
    # previous unicase 2.10.0 program on every valid Unicode scalar.
    oracle = "".join(
        f"{k:X};{' '.join(f'{n:X}' for n in v)}\n" for k, v in rows
    ).encode()
    assert (
        hashlib.sha256(oracle).hexdigest()
        == "d502daec06550a70bc3595f16d2b9f9d476efb9b9d93631c954cc61b11c84f89"
    )
    records = bytearray()
    extra = bytearray()
    i = 0
    while i < len(rows):
        first, value = rows[i]
        i += 1
        if first < 128:
            assert 65 <= first <= 90 and value == (first + 32,)
            continue
        assert first < 1 << 21 and not 0x3400 <= first <= 0x9FFF
        if len(value) > 1:
            expanded = "".join(map(chr, value)).encode()
            assert len(expanded) < 256 and len(extra) < 1 << 24
            records += struct.pack(
                "<II", first | 1 << 31, len(extra) | len(expanded) << 24
            )
            extra += expanded
            continue
        last = first
        step = 1
        if i < len(rows) and rows[i][0] == first + 2:
            step = 2
        while i < len(rows):
            next_cp, target = rows[i]
            if (
                next_cp != last + step
                or target != (value[0] + next_cp - first,)
                or next_cp - first >= 512
            ):
                break
            last = next_cp
            i += 1
        records += struct.pack(
            "<II", first | (last - first) << 21 | (step - 1) << 30, value[0]
        )
    return struct.pack("<I", len(records) // 8) + records + extra, oracle


def block(s):
    numbers = s.split("..")
    return range(int(numbers[0], 16), int(numbers[-1], 16) + 1)


def grapheme_data(data):
    # The low nibble is Grapheme_Cluster_Break. Keep the other two
    # properties independent, including linkers which are not Extend.
    names = [
        "Other",
        "CR",
        "LF",
        "Control",
        "Extend",
        "ZWJ",
        "Regional_Indicator",
        "Prepend",
        "SpacingMark",
        "L",
        "V",
        "T",
        "LV",
        "LVT",
    ]
    flags = bytearray(0x110000)
    for line in data["GraphemeBreakProperty.txt"]:
        cp, tag = map(str.strip, line.split(";"))
        for n in block(cp):
            flags[n] = names.index(tag)
    for line in data["emoji-data.txt"]:
        cp, tag = map(str.strip, line.split(";"))
        if tag == "Extended_Pictographic":
            for n in block(cp):
                flags[n] |= 16
    for line in data["DerivedCoreProperties.txt"]:
        cp, tag, *kind = map(str.strip, line.split(";"))
        if tag == "InCB":
            for n in block(cp):
                flags[n] |= {"Extend": 32, "Linker": 64, "Consonant": 96}[kind[0]]
    for n in range(0xAC00, 0xD7A4):
        assert flags[n] == (12 if (n - 0xAC00) % 28 == 0 else 13)
        flags[n] = 0
    assert not any(flags[0x3400:0xA000]) and not any(flags[32:127])
    assert not any(flags[0x20000:0xE0000]) and not any(flags[0xE1000:])
    # 528 pages. Each has a short sequence of (low byte, new class)
    # transitions. An empty page has two equal offsets.
    offsets = bytearray()
    transitions = bytearray()
    for base in [*range(0, 0x20000, 256), *range(0xE0000, 0xE1000, 256)]:
        offsets += struct.pack("<H", len(transitions))
        current = 0
        for lo, value in enumerate(flags[base : base + 256]):
            if value != current:
                transitions.extend((lo, value))
                current = value
    offsets += struct.pack("<H", len(transitions))
    tests = data["GraphemeBreakTest.txt"]
    assert len(tests) == 853
    return offsets + transitions, ("\n".join(tests) + "\n").encode()


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--data", type=Path, default=ROOT / "target/lab/ucd-18")
    cli.add_argument("--fetch", action="store_true")
    cli.add_argument("--write", action="store_true")
    args = cli.parse_args()
    data = sources(args.data, args.fetch)
    folding, examples = case_data(data)
    breaks, tests = grapheme_data(data)
    for f, raw in [
        (MD / "tables/fold.bin", folding),
        (MD / "tests/data/fold.txt", examples),
        (CORE / "tables/grapheme.bin", breaks),
        (CORE / "tests/data/grapheme.txt", tests),
    ]:
        if args.write:
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(raw)
        if f.read_bytes() != raw:
            raise ValueError(f"Stale {f.name}")
        print(f.relative_to(ROOT), len(raw), hashlib.sha256(raw).hexdigest())
