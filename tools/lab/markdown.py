"""Standalone Markdown measurement drivers. Applications never link the comparison."""

import hashlib
import json
import os
import shutil
import subprocess
import tempfile
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from itertools import islice
from pathlib import Path

from .build import DEV, ROOT, TARGET, digest, save_report, space
from .md_corpus import public
from .md_samples import PrivateCopies, local_vault, minimize

RESULTS = TARGET / "lab/markdown"
EXE = ".exe" if os.name == "nt" else ""


def ensure_budget():
    if os.getenv("GITHUB_ACTIONS") != "true" and space()["status"] == "over":
        raise RuntimeError("Cache budget exhausted. Inspect tools/dev.py space before rebuilding.")


def example(run, name, engine="reference"):
    ensure_budget()
    run.run(
        "compile " + name + " / " + engine,
        "cargo",
        "build",
        "--offline",
        "--locked",
        "-p",
        "violet-document",
        "--no-default-features",
        "--features",
        "trajectory,md-" + engine,
        "--example",
        name,
    )
    built = DEV / "debug/examples" / (name + EXE)
    if name != "md_probe":
        return built
    # Cargo replaces the same destination for both feature selections.
    # Pin the exact programs independently before starting either child.
    dest = RESULTS / (engine + "-" + name + EXE)
    dest.parent.mkdir(parents=True, exist_ok=True)
    if not dest.is_file() or digest(dest) != digest(built):
        with tempfile.TemporaryDirectory(dir=dest.parent) as d:
            tmp = Path(d) / dest.name
            shutil.copy2(built, tmp)
            os.replace(tmp, dest)
    if subprocess.check_output([dest, "--engine"], timeout=5).strip().decode() != engine:
        raise RuntimeError("Unexpected parser feature selection")
    return dest


def replay(run, engine):
    binary = example(run, "markdown_cost", engine)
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


def compare(stream, binaries, deadline=None, private=False):
    failures = []
    total = steps = 0
    with ExitStack() as stack:
        drivers = {k: stack.enter_context(Driver(f)) for k, f in binaries.items()}
        if deadline:

            def interrupt():
                for probe in drivers.values():
                    if probe.child.poll() is None:
                        probe.child.kill()

            timeout = threading.Timer(deadline(), interrupt)
            timeout.daemon = True
            timeout.start()
            stack.callback(timeout.cancel)
        for case, data in stream:
            if deadline:
                deadline()
            try:
                payload = json.dumps(data, ensure_ascii=False).encode() + b"\n"
                for probe in drivers.values():
                    probe.send(payload)
                answers = {k: probe.read() for k, probe in drivers.items()}
            except (RuntimeError, BrokenPipeError) as error:
                if deadline:
                    deadline()
                raise RuntimeError("Probe stopped on " + str(total if private else case)) from error
            n = 1 + len(data.get("edits", []))
            if any(len(a) != n for a in answers.values()):
                raise ValueError("Missing steps in differential probe")
            total += 1
            steps += n - 1
            for step in range(n):
                diff = []
                for name, values in answers.items():
                    value = values[step]
                    if (
                        private
                        and step > 0
                        and step == n - 1
                        and any(value[k] != values[0][k] for k in ("full", "syntax", "nav"))
                    ):
                        diff.append(name + "-inverse")
                    if value["incremental"] != value["full"]:
                        diff.append(name + "-update")
                    if name != "reference" and "reference" in answers:
                        base = answers["reference"][step]
                        diff += [
                            key for key in ("syntax", "nav", "full") if base[key] != value[key]
                        ]
                if diff:
                    failures.append([total if private else case, step, diff])
    return {"cases": total, "edits": steps, "failures": failures}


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
    if boundaries and not local:
        raise ValueError("--boundaries requires explicit --local-vault")
    if local and (quick or ci or os.getenv("GITHUB_ACTIONS")):
        raise ValueError("Private sampling is a separate explicit local action")
    graph(run)
    optimized = optimized or boundaries
    if optimized:
        from .md_large import optimized as driver

        directory = RESULTS / "local-drivers" if local else None
        bins = {k: driver(run, k, "md_probe", directory=directory) for k in ("reference", "native")}
        for kind, program in bins.items():
            if run.run("check " + kind, program, "--engine", capture=True).strip() != kind.encode():
                raise ValueError("Mismatched optimized probe")
    else:
        bins = {k: example(run, "md_probe", k) for k in ("reference", "native")}
    sha = {k: digest(f) for k, f in bins.items()}
    if len(set(sha.values())) != 2:
        raise ValueError("Comparison requires independent builds")
    stamp = time.monotonic()
    if local:
        from .md_boundaries import stress

        source = PrivateCopies(local_vault(), focused=boundaries)
        coverage = {}
        stream = stress(source, coverage) if boundaries else source
        try:
            result = compare(stream, bins, run.remaining, True)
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
                pool.submit(compare, islice(cases, i, None, workers), bins, run.remaining)
                for i in range(workers)
            ]
            for future in futures:
                part = future.result()
                for k in ("cases", "edits", "failures"):
                    result[k] += part[k]
        name = "quick" if quick else "ci" if ci else "public"
    result.update(
        profile="optimized" if optimized else "dev",
        programs=sha,
        seconds=round(time.monotonic() - stamp, 3),
    )
    save_report(RESULTS / (name + ".json"), result)
    print({k: v if k != "failures" else len(v) for k, v in result.items() if k != "programs"})
    if result["failures"]:
        raise ValueError(f"Non-equivalent projections: {result['failures'][:4]}")
    ensure_budget()
    return result


def shrink(run, key):
    """Reduce a reproducible public syntax or projection mismatch. Print only locally."""
    row = next((doc for name, doc in public(128, 128) if name == key), None)
    if not row or os.getenv("GITHUB_ACTIONS"):
        raise ValueError("Choose a public test case on the local machine")
    programs = {k: example(run, "md_probe", k) for k in ("reference", "native")}
    with Driver(programs["reference"]) as a, Driver(programs["native"]) as b:

        def differs(s):
            run.remaining()
            x = a.request({"text": s})[0]
            y = b.request({"text": s})[0]
            return any(x[field] != y[field] for field in ("syntax", "nav", "full"))

        raw = row["text"].encode()
        for changes in [[], *row.get("edits", [])]:
            for i, j, replacement in reversed(changes):
                raw = raw[:i] + replacement.encode() + raw[j:]
            if differs(raw.decode()):
                print(json.dumps(minimize(raw.decode(), differs), ensure_ascii=False))
                return
    print("No full-pass mismatch in this example")
