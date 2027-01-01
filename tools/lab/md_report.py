"""Compose a verified, self-contained comparison. Never write into docs/measurements."""

import json
import math
import statistics
from pathlib import Path

from .build import ROOT, digest, save_report
from .markdown import RESULTS
from .md_trials import ENGINES, HOSTS, TRIAL, check_host, sources

ARCHIVED = ROOT / "docs/measurements/2027-01-01-markdown-engine.json"


def stats(values):
    if not values or any(
        not isinstance(x, (float, int)) or not math.isfinite(x) or x < 0 for x in values
    ):
        raise ValueError("An observation is missing or invalid")
    report = {
        "n": len(values),
        "median": statistics.median(values),
        "min": min(values),
        "max": max(values),
    }
    if len(values) >= 120:
        report["p95"] = sorted(values)[math.ceil(len(values) * 0.95) - 1]
    return report


def summarize(data):
    cost = data["cost"]
    if len(cost["pairs"]) not in (2, 4, 6):
        raise ValueError("Incomplete pairs")
    result = {}
    for engine in ENGINES:
        metrics = {}
        for group in ("prose", "note", "mixed", "table"):
            for k in ("parser", "document"):
                values = [n / 1e6 for pair in cost["pairs"] for n in pair[engine][group][k]]
                metrics[group + "_" + k + "_ms"] = stats(values)
        for row in cost["replay"][engine][:-1]:
            metrics[row["case"] + "_us"] = stats([n / 1000 for n in row["ns"]])
        for obs in cost["cancellation"][engine]:
            values = [v["response_us"] for v in obs["samples"] if "response_us" in v]
            if values:
                metrics["cancel_" + str(obs["bytes"] >> 20) + "_us"] = stats(values)
        if desktop := data.get("desktop"):
            for kind in ("input", "scroll"):
                readings = [
                    r / 1000 for group in desktop["windows"][engine] for r in group[kind]["us"]
                ]
                if len(readings) < 120:
                    raise ValueError("Need 120 valid dispatches per event type")
                metrics[kind + "_ms"] = stats(readings)
            visits = [
                v["paint_us"] / 1000 for pair in desktop["tabs"] for v in pair[engine]["visits"]
            ]
            metrics["tab_paint_ms"] = stats(visits)
        result[engine] = metrics
    return result


def verify(data):
    if data["schema"] != 1 or data["summary"] != summarize(data):
        raise ValueError("Stale or inconsistent comparison summary")
    fingerprint = data["source_sha256"]
    if "validation" in data:
        checks = data["validation"]
        if (
            sum(checks["groups"].values()) != data["public"]["cases"]
            or checks["transitions"] != data["public"]["edits"]
            or sum(data["inventory"]["src"].values()) != data["inventory"]["physical_lines"]["src"]
        ):
            raise ValueError("Historical corpus or source count mismatch")
        if len({r["commit"] for r in data["builds"].values()}) != 1:
            raise ValueError("Archived trials do not share a commit")
    for record in [*data["builds"].values(), data["cost"]]:
        if record["source_sha256"] != fingerprint:
            raise ValueError("Cannot compare different kernel sources")
    if len(set(data["cost"]["programs"].values())) != 2:
        raise ValueError("Duplicate cost driver")
    for values in data["cost"]["replay"].values():
        if (
            len(values) != 8
            or values[-1]["case"] != "cool"
            or values[-1]["after_weight"] * 4 > values[-1]["rebuilt_weight"] * 5
        ):
            raise ValueError("Unverified or incomplete edit replay")
    for group in ("public", "local"):
        if group in data and (data[group]["failures"] or not data[group]["cases"]):
            raise ValueError("Unresolved differential case")
    if "local" in data and data["local"]["unchanged"] != data["local"]["cases"]:
        raise ValueError("Private sample integrity check did not complete")
    if desktop := data.get("desktop"):
        if len(desktop["pixels"]) != 12 or any(p["mismatches"] != 0 for p in desktop["pixels"]):
            raise ValueError("Incomplete pixel comparisons")
        for name, sha in desktop["programs"].items():
            if data["builds"]["linux-x64"]["engines"][name]["sha256"] != sha:
                raise ValueError("Desktop metrics are for another build")
    if data["large"]["program"] != data["cost"]["programs"]["native"]:
        raise ValueError("Large-file probe does not match the native driver")
    if desk := data.get("desktop"):
        if desk["source_sha256"] != fingerprint:
            raise ValueError("Desktop input mismatch")
        modes = {(v["scale"], v["mode"]) for v in desk["pixels"]}
        if modes != {(s, m) for s in (1, 1.25, 1.5, 2) for m in ("reading", "live", "source")}:
            raise ValueError("Duplicate or missing pixel comparisons")
    if check := data["large"].get("desktop"):
        if (
            not all(check[k] for k in ("manual_save", "undo_redo", "reopened", "bom_crlf"))
            or check["sha256"] != data["builds"]["linux-x64"]["engines"]["native"]["sha256"]
        ):
            raise ValueError("Invalid large-file round trip")
    if "local" in data and set(data["local"]) != {
        "cases",
        "edits",
        "bytes",
        "failures",
        "unchanged",
    }:
        raise ValueError("Unexpected private sample metadata")
    for host, record in data["builds"].items():
        if host not in HOSTS or record["host"] != host or set(record["engines"]) != set(ENGINES):
            raise ValueError("Build pair missing")
        engines = record["engines"]
        if engines["native"]["external_markdown"] or engines["reference"]["external_markdown"] != [
            "pulldown-cmark"
        ]:
            raise ValueError("Invalid runtime graph")
        if engines["native"]["sha256"] == engines["reference"]["sha256"]:
            raise ValueError("Trial images are identical")
    from .md_large import SIZES

    if tuple(r["bytes"] for r in data["large"]["rows"]) != SIZES:
        raise ValueError("A threshold sample is missing")
    if any(
        (row["bytes"] > 20 << 20) != row["windowed"]
        or not row["undo"]
        or row["verified_views"] != 378
        or row["windowed"]
        and (
            row["scan_bytes"] != row["bytes"]
            or row["peak_bytes"] > 16 << 20
            or row["held_bytes"] > 32 << 20
        )
        for row in data["large"]["rows"]
    ):
        raise ValueError("Incomplete threshold sweep")
    return True


def read(name):
    location = RESULTS / (name + ".json")
    if not location.is_file():
        raise ValueError("No local evidence for " + name)
    return json.loads(location.read_bytes())


def assemble(local=False):
    stamp = sources()
    images = {
        name: check_host(TRIAL / name, name, stamp)
        for name in HOSTS
        if (TRIAL / name / "build.json").exists()
    }
    result = {
        "schema": 1,
        "source_sha256": stamp,
        "builds": images,
        "cost": read("cost"),
        "large": read("large"),
    }
    diff = read("ci")
    if diff["seeds"] != 128 or diff["steps"] != 128 or diff["edits"] != 16384:
        raise ValueError("Run md-diff --ci")
    result["public"] = diff
    archive = TRIAL / "windows-x64.zip"
    if archive.is_file() and "windows-x64" in images:
        result["windows_zip"] = digest(archive)
    if local:
        counts = read("vault")
        if counts["failures"]:
            raise ValueError("Resolve private differences locally")
        # Explicit allowlist. Paths, text, file hashes and failure IDs stay local.
        result["local"] = {k: int(counts[k]) for k in ("cases", "edits", "unchanged", "bytes")}
        result["local"]["failures"] = []
    if (RESULTS / "desktop.json").exists():
        result["desktop"] = read("desktop")
    result["summary"] = summarize(result)
    verify(result)
    return result


def script_data(data):
    """Break only at JSON token boundaries. Never interpolate executable strings."""
    raw = json.dumps(data, ensure_ascii=False, separators=(",", ":"), allow_nan=False).replace(
        "<", r"\u003c"
    )
    out = []
    start = 0
    quoted = escaped = False
    for i, c in enumerate(raw):
        if escaped:
            escaped = False
        elif c == "\\":
            escaped = True
        elif c == '"':
            quoted = not quoted
        elif c == "," and not quoted and i - start >= 250:
            out.append(raw[start : i + 1])
            start = i + 1
    out.append(raw[start:])
    return "\n".join(out)


def html(data):
    verify(data)
    src = Path(__file__).with_name("md_report.html").read_text("utf8")
    logo = (ROOT / "assets/brand/strelitzia.svg").read_text("utf8")
    raw = script_data(data)
    return src.replace("@@STRELITZIA@@", logo).replace("@@REPORT@@", raw)


def write(data, dest=TRIAL):
    output = html(data)
    dest.mkdir(parents=True, exist_ok=True)
    files = ["comparison.json", "comparison.html"]
    for host, record in data["builds"].items():
        if not (dest / host).is_dir():
            continue
        if check_host(dest / host, host, data["source_sha256"]) != record:
            raise ValueError("Report and staged programs differ")
        files.append(host + "/build.json")
        for engine, info in record["engines"].items():
            files.extend(host + "/" + engine + "/" + name for name in info["files"])
    if "windows_zip" in data and (dest / "windows-x64.zip").is_file():
        if digest(dest / "windows-x64.zip") != data["windows_zip"]:
            raise ValueError("Windows archive changed")
        files.append("windows-x64.zip")
    save_report(dest / "comparison.json", data)
    (dest / "comparison.html").write_text(output, encoding="utf-8", newline="\n")
    checks = "".join(f"{digest(dest / rel)}  {rel}\n" for rel in sorted(files))
    (dest / "SHA256SUMS").write_text(checks, encoding="utf-8", newline="\n")
    print("Compared", list(data["builds"]), "·", len(files), "files ·", dest / "comparison.html")


def report(args):
    if args.measure or args.desktop:
        from . import md_metrics

        if args.measure:
            md_metrics.collect(args.cpu)
        if args.desktop:
            md_metrics.desktop()
        if not args.render:
            return
    data = (
        json.loads(ARCHIVED.read_bytes()) if args.archived else assemble(args.include_local_counts)
    )
    write(data)
