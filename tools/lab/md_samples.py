"""Deterministic public test streams and explicit, read-only private sampling."""

import hashlib
import itertools
import os
import tomllib
from pathlib import Path

from .build import TARGET

MAX_BYTES = 32 << 20
MAX_FILES = 64


def local_vault():
    location = os.getenv("STRELITZIA_VAULT")
    if not location:
        cfg = TARGET / "local.toml"
        if cfg.exists():
            location = tomllib.loads(cfg.read_text("utf-8")).get("markdown_vault")
    if not location or not Path(location).is_absolute():
        raise ValueError("Set STRELITZIA_VAULT to the local notes directory")
    base = Path(location)
    if not base.is_dir() or base.is_symlink():
        raise ValueError("Cannot read the configured local vault")
    return base


def sample(root, *, focused=False):
    """Interleave log-sized strata. Avoid following links and cap the input budget."""
    strata = {}
    for folder, dirs, files in os.walk(root, followlinks=False):
        dirs[:] = sorted(d for d in dirs if not d.startswith(".") and d != "node_modules")
        for file in files:
            if file.startswith(".") or not file.lower().endswith((".md", ".markdown")):
                continue
            path = Path(folder, file)
            if path.is_symlink() or not path.is_file():
                continue
            n = path.stat().st_size
            if 0 < n <= 20 << 20:
                key = hashlib.sha256(os.fsencode(path.relative_to(root))).digest()
                strata.setdefault(n.bit_length() // 2, []).append((key, path, n))
    total = count = 0
    if focused:
        # Choose by metadata alone. Never read the entire vault to rank the sample.
        items = sorted(itertools.chain.from_iterable(strata.values()), key=lambda a: (-a[2], a[0]))
        halves = MAX_FILES // 2
        order = itertools.chain(items[:halves], sorted(items[halves:]))
    else:
        groups = itertools.zip_longest(*(sorted(strata[k]) for k in sorted(strata, reverse=True)))
        order = itertools.chain.from_iterable(groups)
    for entry in order:
        if not entry or total + entry[-1] > MAX_BYTES:
            continue
        _, path, n = entry
        if count >= MAX_FILES:
            return
        total += n
        count += 1
        yield path, n


class PrivateCopies:
    """Only decoded bytes enter the test processes. No path or filename crosses stdin."""

    def __init__(self, root, *, focused=False):
        self.root = root
        self.focused = focused
        self.before = {}
        self.bytes = 0
        self.checked = 0

    def copies(self):
        for path, size in sample(self.root, focused=self.focused):
            try:
                if path.is_symlink() or not path.resolve().is_relative_to(self.root.resolve()):
                    raise RuntimeError("Vault membership changed")
                with path.open("rb") as src:
                    raw = src.read(size + 1)
                if len(raw) != size:
                    raise RuntimeError("A vault file changed during the read-only check")
                text = raw.decode("utf-8")
            except UnicodeDecodeError:
                continue
            except OSError:
                raise RuntimeError("Cannot read a selected vault sample") from None
            self.bytes += size
            self.before[path] = hashlib.sha256(raw).digest()
            yield len(self.before), raw, text
        if not self.before:
            raise ValueError("No UTF-8 Markdown samples")

    def __iter__(self):
        for ordinal, _, text in self.copies():
            # The edit and its inverse affect only a disposable in-memory Rope.
            at = len(text[: len(text) // 2].encode("utf-8"))
            yield (
                ordinal,
                {
                    "text": text,
                    "edits": [[[at, at, "甲"]], [[at, at + 3, ""]]],
                },
            )

    def verify(self):
        for path, before in self.before.items():
            try:
                with path.open("rb") as src:
                    after = hashlib.file_digest(src, "sha256").digest()
            except OSError:
                raise RuntimeError("Unable to re-read a vault sample") from None
            if before != after:
                raise RuntimeError("A vault sample changed independently during verification")
            self.checked += 1


def minimize(text, differs):
    """Delta debugging of a public example. Does not persist source text."""
    for split in (lambda s: s.splitlines(keepends=True), list):
        parts = split(text)
        n = 2
        while len(parts) > 1:
            width = (len(parts) + n - 1) // n
            for at in range(0, len(parts), width):
                keep = parts[:at] + parts[at + width :]
                if keep and differs("".join(keep)):
                    parts = keep
                    n = max(2, n - 1)
                    break
            else:
                if n >= len(parts):
                    break
                n = min(n * 2, len(parts))
        text = "".join(parts)
    return text
