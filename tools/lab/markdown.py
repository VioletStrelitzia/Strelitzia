"""Standalone Markdown measurement drivers. Applications never link the comparison."""

import hashlib
import json
import os
import subprocess
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from itertools import islice

from .build import DEV, ROOT, TARGET, digest, save_report, space
from .md_corpus import public
from .md_samples import PrivateCopies, local_vault, minimize

RESULTS = TARGET / "lab/markdown"
EXE = ".exe" if os.name == "nt" else ""


def ensure_budget():
    if os.getenv("GITHUB_ACTIONS") != "true" and space()["status"] == "over":
        raise RuntimeError(
            "Cache budget exhausted. Inspect tools/dev.py space before rebuilding."
        )


def example(run, name):
    ensure_budget()
    run.run(
        "compile " + name,
        "cargo",
        "build",
        "--offline",
        "--locked",
        "-p",
        "violet-document",
        "--example",
        name,
    )
    return DEV / "debug/examples" / (name + EXE)


def replay(run):
    binary = example(run, "markdown_cost")
    engine = "native"
    raw = run.run("edit and cold-page replay", binary, "--replay", capture=True)
    rows = [json.loads(line) for line in raw.splitlines()]
    if len(rows) != 8 or rows[-1]["case"] != "cool":
        raise ValueError("Incomplete replay")
    if rows[-1]["after_weight"] * 4 > rows[-1]["rebuilt_weight"] * 5:
        raise ValueError("Unexpected retention after repacking")
    for row in rows[:-1]:
        if row["fallback"] != "None" or row["parsed_bytes"] > 65536:
            raise ValueError("Replayed ordinary edit parsed the whole document")
    save_report(
        RESULTS / ("replay-" + engine + ".json"),
        {"engine": engine, "sha256": digest(binary), "profile": "dev", "rows": rows},
    )
    print(json.dumps(rows))


class Driver:
    def __init__(self, exe):
        self.exe = exe

    def __enter__(self):
        self.child = subprocess.Popen(
            [self.exe],
            cwd=ROOT,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        return self

    def send(self, raw):
        self.child.stdin.write(raw)
        self.child.stdin.flush()

    def request(self, data):
        self.send(json.dumps(data, ensure_ascii=False).encode() + b"\n")
        return self.read()

    def read(self):
        raw = self.child.stdout.readline()
        if not raw:
            raise RuntimeError("Markdown probe terminated")
        return json.loads(raw)

    def __exit__(self, *args):
        if self.child.poll() is None:
            try:
                self.child.stdin.close()
            except BrokenPipeError:
                pass
            try:
                self.child.wait(3)
            except subprocess.TimeoutExpired:
                self.child.kill()
                self.child.wait()
        self.child.stdout.close()


def signature(data, rows):
    # Commit 3b2dc1e. Both independent parsers and incremental rebuilds
    # agreed before recording. Include every state, the input and edit list.
    values = [data, [[v["syntax"], v["nav"], v["full"]] for v in rows]]
    raw = json.dumps(values, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return hashlib.sha256(raw.encode()).hexdigest()


def expectations():
    rows = (
        (ROOT / "benchmarks/fixtures/markdown.sha256").read_text("ascii").splitlines()
    )
    result = {line[66:]: line[:64] for line in rows}
    if len(rows) != len(result) or len(result) != 1619:
        raise ValueError("Incomplete or duplicate frozen Markdown expectations")
    return result


def compare(stream, binary, deadline=None, private=False):
    failures = []
    total = steps = frozen = 0
    golden = {} if private else expectations()
    with ExitStack() as stack:
        probe = stack.enter_context(Driver(binary))
        if deadline:
            timeout = threading.Timer(deadline(), probe.child.kill)
            timeout.daemon = True
            timeout.start()
            stack.callback(timeout.cancel)
        for case, data in stream:
            if deadline:
                deadline()
            key = total if private else case
            try:
                rows = probe.request(data)
            except (RuntimeError, BrokenPipeError) as error:
                if deadline:
                    deadline()
                raise RuntimeError(f"Probe stopped on {key}") from error
            count = len(data.get("edits", []))
            if len(rows) != 1 + count:
                raise ValueError("Missing steps in differential probe")
            if not private and not case.startswith("repo/"):
                label = case + (f"/{count}" if case.startswith("seed-") else "")
                if golden.get(label) != signature(data, rows):
                    failures.append([case, "frozen"])
                frozen += 1
            total += 1
            steps += count
            for step, row in enumerate(rows):
                diff = []
                if row["syntax"] != row["rope"]:
                    diff.append("rope")
                if row["incremental"] != row["full"]:
                    diff.append("update")
                if (
                    private
                    and step == count
                    and any(row[k] != rows[0][k] for k in ("syntax", "full", "nav"))
                ):
                    diff.append("inverse")
                if diff:
                    failures.append([key, step, diff])
    return {"cases": total, "edits": steps, "frozen": frozen, "failures": failures}


def graph(run):
    raw = run.run(
        "development host dependency graph",
        "cargo",
        "tree",
        "--locked",
        "--offline",
        "-p",
        "violet-app",
        "--edges",
        "normal",
        "--prefix",
        "none",
        capture=True,
    )
    names = {row.split()[0] for row in raw.decode("utf8").splitlines() if row}
    forbidden = {
        "pulldown-cmark",
        "comrak",
        "markdown",
        "markdown-it",
        "markdown-rs",
        "cmark",
    }
    if "violet-markdown-native" not in names or names.intersection(forbidden):
        raise RuntimeError(
            "Default host is missing the native parser or has an external Markdown dependency"
        )


def diff(run, quick=False, ci=False, local=False, optimized=False, *, boundaries=False):
    if ci and quick:
        raise ValueError("--ci requires the complete corpus")
    if boundaries and not local:
        raise ValueError("--boundaries requires explicit --local-vault")
    if local and (quick or ci or os.getenv("GITHUB_ACTIONS")):
        raise ValueError("Private sampling is a separate explicit local action")
    graph(run)
    optimized = optimized or boundaries
    if optimized:
        from .md_large import optimized as driver

        directory = RESULTS / "local-drivers" if local else None
        binary = driver(run, "md_probe", directory=directory)
    else:
        binary = example(run, "md_probe")
    if run.run("check native", binary, "--engine", capture=True).strip() != b"native":
        raise ValueError("Unexpected probe engine")
    sha = {"native": digest(binary)}
    stamp = time.monotonic()
    if local:
        from .md_boundaries import stress

        source = PrivateCopies(local_vault(), focused=boundaries)
        coverage = {}
        stream = stress(source, coverage) if boundaries else source
        try:
            result = compare(stream, binary, run.remaining, True)
        finally:
            source.verify()
        result.update(unchanged=source.checked, bytes=source.bytes)
        if boundaries:
            result.update(boundaries=coverage)
        name = "boundaries" if boundaries else "vault"
    else:
        seeds, steps = (128, 128) if ci else (16, 32)
        cases = list(public(seeds, steps, quick))
        # Do not expose even public text or reference output in CI logs.
        result = {
            "cases": 0,
            "edits": 0,
            "failures": [],
            "frozen": 0,
            "seeds": seeds,
            "steps": steps,
        }
        fingerprint = hashlib.sha256()
        for key, case in cases:
            fingerprint.update(json.dumps([key, case], sort_keys=True).encode() + b"\n")
        result["corpus_sha256"] = fingerprint.hexdigest()
        workers = 2 if (os.cpu_count() or 1) >= 4 else 1
        with ThreadPoolExecutor(max_workers=workers) as pool:
            futures = [
                pool.submit(
                    compare, islice(cases, i, None, workers), binary, run.remaining
                )
                for i in range(workers)
            ]
            for future in futures:
                part = future.result()
                for k in ("cases", "edits", "frozen", "failures"):
                    result[k] += part[k]
        required = (0 if quick else 1018 + 432) + 25 + seeds
        if result["frozen"] != required or result["edits"] != steps * seeds:
            raise ValueError("Incomplete frozen corpus or edit histories")
        name = "quick" if quick else "ci" if ci else "public"
    result.update(
        profile="optimized" if optimized else "dev",
        programs=sha,
        seconds=round(time.monotonic() - stamp, 3),
    )
    save_report(RESULTS / (name + ".json"), result)
    print(
        {
            k: v if k != "failures" else len(v)
            for k, v in result.items()
            if k != "programs"
        }
    )
    if result["failures"]:
        raise ValueError(f"Non-equivalent projections: {result['failures'][:4]}")
    ensure_budget()
    return result


def shrink(run, key):
    """Reduce a reproducible public flat versus Rope syntax mismatch. Print only locally."""
    row = next((doc for name, doc in public(128, 128) if name == key), None)
    if not row or os.getenv("GITHUB_ACTIONS"):
        raise ValueError("Choose a public test case on the local machine")
    with Driver(example(run, "md_probe")) as probe:

        def differs(s):
            run.remaining()
            state = probe.request({"text": s})[0]
            return state["syntax"] != state["rope"]

        raw = row["text"].encode()
        for changes in [[], *row.get("edits", [])]:
            for i, j, replacement in reversed(changes):
                raw = raw[:i] + replacement.encode() + raw[j:]
            if differs(raw.decode()):
                print(json.dumps(minimize(raw.decode(), differs), ensure_ascii=False))
                return
    print("No full-pass mismatch in this example")
