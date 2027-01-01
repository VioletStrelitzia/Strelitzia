"""Small, headless Markdown comparisons. Never rewrite trial or release evidence."""

import json
import platform
import statistics

from .build import Run, digest, save_report, source_id
from .markdown import EXE, RESULTS, ensure_budget
from .md_large import optimized
from .md_metrics import parse, pin_cpu
from .md_report import ARCHIVED, stats
from .md_trials import ENGINES

DIRECTORY = RESULTS / "profile"
GOALS = (("mixed", "parser", 5), ("mixed", "document", 11), ("table", "document", 4.5))


def baseline():
    # Opt-in only. Never discover executables by scanning a working directory.
    expected = json.loads(ARCHIVED.read_bytes())["cost"]["programs"]
    old = {}
    for k in ENGINES:
        f = RESULTS / ("markdown_cost-" + k + EXE)
        if not f.is_file() or f.is_symlink() or digest(f) != expected[k]:
            raise ValueError("Missing reviewed " + k + " probe. Omit --with-archived.")
        old["old_" + k] = f
    return old


def decode(raw, fixture):
    header, *rows = map(json.loads, raw.splitlines())
    if header["scene"] != fixture or min(header[k] for k in ("bytes", "events", "leaves")) < 1:
        raise ValueError("Unidentified Markdown scene")
    if [r["stage"] for r in rows] != ["flat", "rope", "document"]:
        raise ValueError("Incomplete phase sequence")
    for row in rows:
        times = row["build_drop_ns"]
        if (
            len(times) != 6
            or any(len(t) != 2 or min(t) < 0 for t in times)
            or not 0 <= row["result_bytes"] <= row["peak_bytes"]
            or row["allocations"] < 1
        ):
            raise ValueError("Invalid stage measurement")
    for row in rows:
        header[row.pop("stage")] = row
    return header


def summarize(pairs):
    if (
        len(pairs) not in (2, 4)
        or not set(ENGINES).issubset(pairs[0])
        or any(pair.keys() != pairs[0].keys() for pair in pairs)
    ):
        raise ValueError("Incomplete timing pairs")
    outputs = {}
    for name in pairs[0]:
        out = outputs[name] = {}
        for fixture, op, goal in GOALS:
            rows = [p[name][fixture] for p in pairs]
            if any(
                r["bytes"] != pairs[0]["native"][fixture]["bytes"]
                or len(r[op]) != 6
                or any(type(v) is not int or v < 0 for v in r[op])
                for r in rows
            ):
                raise ValueError("Different fixture sizes or sample counts")
            values = [v / 1e6 for r in rows for v in r[op]]
            out[fixture + "_" + op] = {
                **stats(values),
                "goal_ms": goal,
                "within_goal": sum(v <= goal for v in values),
                "pair_medians": [statistics.median(r[op]) / 1e6 for r in rows],
            }
    return outputs


def profile(cpu, count, with_archived):
    run = Run()
    prefix = pin_cpu(cpu)
    stamp = source_id()
    old = baseline() if with_archived else {}
    tools = {k: optimized(run, k, directory=DIRECTORY) for k in ENGINES}
    tools.update(old)
    identifiers = {k: digest(f) for k, f in tools.items()}

    def capture(k, *args):
        return run.run(" ".join((k, *args)), *prefix, tools[k], *args, capture=True)

    # Reverse each pair. Swap the two pairs on the second pass so each
    # executable occupies every position once when using the archived pair.
    order = ["old_native", "native", "reference", "old_reference"] if old else list(ENGINES)
    pairs = []
    for i in range(count):
        if i == 2:
            order = order[2:] + order[:2]
        pairs.append({k: parse(capture(k), "time") for k in order})
        order.reverse()
    summary = summarize(pairs)
    heap = {k: parse(capture(k, "--heap"), "heap") for k in tools}
    phases = {}
    for scene in ("prose", "mixed", "table"):
        group = phases[scene] = {k: decode(capture(k, "--stages", scene), scene) for k in ENGINES}
        for key in ("bytes", "check", "events", "leaves"):
            if group["native"][key] != group["reference"][key]:
                raise ValueError("Different phase inputs or event summaries")
        for k in ENGINES:
            if group[k]["bytes"] != pairs[0][k][scene]["bytes"]:
                raise ValueError("Timing and phase input sizes disagree")
    if source_id() != stamp or any(digest(tools[k]) != sha for k, sha in identifiers.items()):
        raise ValueError("Source or executable changed during measurement")
    ensure_budget()
    save_report(
        DIRECTORY / "results.json",
        {
            "schema": 1,
            "inputs_sha256": stamp,
            "cpu": cpu,
            "architecture": platform.machine(),
            "os": platform.system(),
            "programs": identifiers,
            "sequence": [list(pair) for pair in pairs],
            "pairs": pairs,
            "heap": heap,
            "phases": phases,
            "summary": summary,
        },
    )
    for k, entries in summary.items():
        print(
            k,
            *(
                f"{name} {r['median']:.3f} ms ({r['within_goal']}/{r['n']})"
                for name, r in entries.items()
            ),
        )
    print("Raw samples and allocations · target/lab/markdown/profile/results.json")


def local_profile(cpu, count):
    """Run in-memory copies in paired order. No private files, titles or hashes in the record."""
    import os
    import subprocess

    from .md_samples import PrivateCopies, local_vault

    if os.getenv("GITHUB_ACTIONS"):
        raise ValueError("Local profiling is unavailable in CI")
    run = Run()
    prefix = pin_cpu(cpu)
    source = PrivateCopies(local_vault(), focused=True)
    programs = {k: optimized(run, k, directory=DIRECTORY / "batch") for k in ENGINES}
    order = list(ENGINES)
    pairs = []
    env = run.env.copy()
    env.pop("STRELITZIA_VAULT", None)
    payload = bytearray()
    try:
        for _, raw, _ in source.copies():
            payload.extend(len(raw).to_bytes(4, "little"))
            payload.extend(raw)
        payload.extend(bytes(4))
        for _ in range(count):
            sample = {}
            for k in order:
                p = subprocess.run(
                    [*prefix, programs[k], "--batch"],
                    input=payload,
                    env=env,
                    capture_output=True,
                    timeout=run.remaining(),
                    check=True,
                )
                row = json.loads(p.stdout)
                validate_batch(row, len(source.before), source.bytes)
                sample[k] = row
            pairs.append(sample)
            order.reverse()
    finally:
        payload.clear()
        source.verify()
    report = {
        "pairs": pairs,
        "unchanged": source.checked,
        "bytes": source.bytes,
        "cpu": cpu,
        "programs": {k: digest(f) for k, f in programs.items()},
    }
    save_report(DIRECTORY / "vault.json", report)
    for name in ENGINES:
        values = [p[name] for p in pairs]
        print(
            name,
            *(
                metric
                + " "
                + str(
                    round(
                        statistics.median(x for sample in values for x in sample[metric]) / 1e6, 3
                    )
                )
                + " ms"
                for metric in ("parser_ns", "document_ns")
            ),
            "peak B",
            max(s["max_parser_bytes"] for s in values),
        )
    print(source.checked, "files verified · target/lab/markdown/profile/vault.json")


def validate_batch(row, count, size):
    expected = {
        "bytes",
        "documents",
        "parser_ns",
        "document_ns",
        "max_parser_bytes",
        "estimated_bytes",
    }
    if (
        set(row) != expected
        or row["documents"] != count
        or row["bytes"] != size
        or any(
            len(row[k]) != 3 or any(type(t) is not int or t < 0 for t in row[k])
            for k in ("parser_ns", "document_ns")
        )
        or any(
            type(row[k]) is not int or row[k] < 0 for k in ("max_parser_bytes", "estimated_bytes")
        )
    ):
        raise ValueError("Unexpected local batch output")
