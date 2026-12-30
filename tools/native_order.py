"""Supplement Callgrind function order with repeatable native code-page observations."""

import hashlib
import json
import os
import re
import shutil
import subprocess
from collections import Counter
from pathlib import Path

WORKLOADS = ("Empty", "Gradient descent.md", "TenMiB.txt")
PAGE = 4096


def layout(image):
    """Map defined Rust text labels back to ELF file offsets, never to live addresses."""
    sections = subprocess.check_output(
        ["readelf", "-SW", image], env=dict(os.environ, LC_ALL="C")
    )
    text = re.search(rb"\]\s+\.text\s+PROGBITS\s+(\w+)\s+(\w+)\s+(\w+)", sections)
    if not text:
        raise ValueError("Expected an ELF text section")
    address, offset, size = (int(v, 16) for v in text.groups())
    names = subprocess.check_output(
        ["nm", "-nS", "--defined-only", str(image) + ".debug"], text=True
    )
    matches = re.findall(r"^([a-f0-9]+) ([a-f0-9]+) [tT] (\S+)", names, re.MULTILINE)
    return offset + size, [
        (n, int(a, 16) - address + offset, int(s, 16)) for a, s, n in matches
    ]


def covered(directory, expected, start, end):
    images = json.loads((directory / "images.json").read_bytes())
    if images != {"current": expected}:
        raise ValueError("Page samples belong to another build")
    samples = json.loads((directory / "native-pages.json").read_bytes())
    result = {}
    for name in WORKLOADS:
        observations = samples[name]
        if not 2 <= len(observations) <= 32 or not all(observations):
            raise ValueError("Missing repeated page observations")
        common = set.intersection(*(set(row) for row in observations))
        result[name] = {i for i in common if start <= i < end and i % PAGE == 0}
    return result


def augment(symbols, order, hits, pages, boundary):
    """Keep existing work groups intact. Skip ambiguous symbols and large untraced bodies."""
    occurrences = Counter(n for n, _, _ in symbols)
    previous = set(order)
    selected = set()
    output = []
    for name in WORKLOADS:
        active = hits[name] | {"_start", "main"}
        for n in order:
            if n in active and n not in selected:
                output.append(n)
                selected.add(n)
        for n, offset, size in symbols:
            if (
                not n.startswith("_R")
                or n in previous
                or n in selected
                or occurrences[n] != 1
                or not 0 < size <= 32768
                or offset < boundary
            ):
                continue
            if any(
                p in pages[name]
                for p in range(offset - offset % PAGE, offset + size, PAGE)
            ):
                selected.add(n)
                output.append(n)
    if [n for n in output if n in previous] != order:
        raise ValueError("Input workload order no longer matches Callgrind")
    return output


def extend(image: Path, training: Path, previous: Path, observations, dest: Path):
    """Use the intersection of two independent file copies to limit readahead noise."""
    subprocess.run(
        ["node", "tools/startup-order.mjs", image, previous, "--check"], check=True
    )
    if (
        not (training / "startup.order").read_bytes()
        == (previous / "startup.order").read_bytes()
    ):
        raise ValueError("Previous order and training order differ")
    with image.open("rb") as f:
        expected = {
            "bytes": image.stat().st_size,
            "sha256": hashlib.file_digest(f, "sha256").hexdigest(),
        }
    order = (previous / "startup.order").read_text().splitlines()
    end, symbols = layout(image)
    original = set(order)
    boundary = max(o + n for k, o, n in symbols if k in original)
    a, b = observations
    if a.samefile(b):
        raise ValueError("Supply two independent coverage runs")
    pages = covered(a, expected, boundary, end)
    other = covered(b, expected, boundary, end)
    hits = {}
    for i, name in enumerate(WORKLOADS):
        pages[name].intersection_update(other[name])
        calls = (training / f"calls-{i}").read_text()
        hits[name] = set(re.findall(r"^fn=(_R\S+)$", calls, re.MULTILINE))
    merged = augment(symbols, order, hits, pages, boundary)
    dest.mkdir()
    shutil.copyfile(previous / "startup.pages", dest / "startup.pages")
    (dest / "startup.order").write_text("\n".join(merged) + "\n")
    print(f"Native coverage added {len(merged) - len(order)} functions", flush=True)


def refresh(image: Path, final: Path):
    """Re-rank after relinking. Do not keep hints for displaced code pages."""
    previous = json.loads((final / "images.json").read_bytes())
    with image.open("rb") as src:
        if (
            previous["current"]["sha256"]
            != hashlib.file_digest(src, "sha256").hexdigest()
        ):
            raise ValueError("Stale final coverage")
    rows = json.loads((final / "native-pages.json").read_bytes())
    raw = subprocess.check_output(
        ["readelf", "-SW", image], env=dict(os.environ, LC_ALL="C")
    )
    ranges = {}
    for section, letter in [(b".rodata", "r"), (b".text", "x")]:
        sec = re.search(
            rb"\]\s+" + re.escape(section) + rb"\s+PROGBITS\s+\w+\s+(\w+)\s+(\w+)", raw
        )
        if not sec:
            raise ValueError("Missing startup section")
        offset, size = (int(part, 16) for part in sec.groups())
        ranges[letter] = range(offset, offset + size)
    target = final / "startup.pages"
    old = target.read_text().strip()
    if not re.fullmatch(r"[.rtx]{1,512}", old) or "t" not in old:
        raise ValueError("Invalid initial page plan")
    hints = [char if char == "t" else "." for char in old.ljust(512, ".")]
    scores = Counter()
    hottest = Counter()
    kinds = {}
    for workload in WORKLOADS:
        samples = rows[workload]
        if not 2 <= len(samples) <= 32 or not all(samples):
            raise ValueError("Incomplete workload coverage")
        counts = Counter()
        for pages in samples:
            for page in set(pages):
                block = page // (128 << 10)
                if block < 0 or block >= len(hints) or hints[block] == "t":
                    continue
                for kind, bounds in ranges.items():
                    if page in bounds:
                        counts[block] += 1
                        kinds[block] = kind
                        break
        for block, count in counts.items():
            hits = count / len(samples)
            scores[block] += hits
            hottest[block] = max(hottest[block], hits)
    for block in sorted(scores, key=lambda b: (-scores[b], b)):
        if hints.count(".") <= 512 - 112:
            break
        if scores[block] >= 6 or hottest[block] >= 4:
            hints[block] = kinds[block]
    target.write_text("".join(hints).rstrip(".") + "\n")
