"""Count the locked dialect. Optional study utility. Requires Pygments 2.21.0."""

import hashlib
import io
import json
from pathlib import PurePosixPath
import re
import tarfile
from collections import Counter

from .build import ROOT
from .md_corpus import locked_archive

# Inclusive source lines in the authenticated 0.13.6 tarball. Review the
# feature branches and generated tables again for each dependency upgrade.
DISABLED = {
    "lib": ((80, 81), (83, 84)),
    "html": ((1, 631),),
    "main": ((1, 220),),
    "firstpass": ((2352, 2358), (2406, 2410), (2434, 2437), (2580, 2849)),
    "strings": ((94, 151),),
}
TABLES = {"entities": ((25, 2151),), "puncttable": ((25, 34), (36, 764), (766, 1494))}


def count(stem, text):
    from pygments import lex
    from pygments.lexers import RustLexer
    from pygments.token import Comment, String

    lines = lex(text, RustLexer(ensurenl=False, stripnl=False))
    clean = "".join(
        re.sub(r"[^\n]", " ", s)
        if (t in Comment and t not in Comment.Preproc) or t in String.Doc
        else s
        for t, s in lines
    )
    result = Counter()
    testing = False
    for i, (line, code) in enumerate(zip(text.splitlines(), clean.splitlines(), strict=True), 1):
        testing |= line == "#[cfg(test)]"
        if any(a <= i <= b for a, b in DISABLED.get(stem, ())):
            k = "optional"
        elif testing:
            k = "test"
        elif any(a <= i <= b for a, b in TABLES.get(stem, ())):
            k = "table"
        elif not line.strip():
            k = "blank"
        elif not code.strip():
            k = "comment"
        elif "cfg_attr(rustbuild" in line or 'cfg_attr(feature = "serde"' in line:
            k = "disabled_attr"
        else:
            k = "logic"
        result[k] += 1
    return result


def measure():
    import pygments

    stem, data = locked_archive()
    if stem != "pulldown-cmark-0.13.6":
        raise ValueError("Review interval annotations after upgrade")
    total, src = Counter(), Counter()
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
        for entry in archive:
            file = PurePosixPath(entry.name).relative_to(stem)
            if file.suffix != ".rs":
                continue
            raw = archive.extractfile(entry).read()
            total[file.parts[0]] += len(raw.splitlines())
            if file.parts[0] == "src":
                src.update(count(file.stem, raw.decode()))
    if sum(src.values()) != total["src"]:
        raise ValueError("Double-count or missing category")
    sources = {}
    for folder in ("violet-markdown", "violet-markdown-native"):
        files = list((ROOT / "crates" / folder / "src").rglob("*.rs"))
        sources[folder] = {
            "rs": len(files),
            "lines": sum(len(p.read_bytes().splitlines()) for p in files),
        }
    return {
        "package": stem,
        "compressed_bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
        "pygments": pygments.__version__,
        "physical_lines": dict(total),
        "src": dict(src),
        "workstation": sources,
    }


if __name__ == "__main__":
    print(json.dumps(measure(), indent=2))
