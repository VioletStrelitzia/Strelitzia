"""Standalone Markdown measurement drivers. Applications never link the comparison."""

import json
import os
import subprocess
from contextlib import ExitStack

from .build import DEV, ROOT, TARGET, digest, save_report, space
from .md_corpus import public

RESULTS = TARGET / "lab/markdown"
EXE = ".exe" if os.name == "nt" else ""


def ensure_budget():
    if space()["status"] == "over":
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
    return DEV / "debug/examples" / (name + EXE)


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

    def request(self, data):
        self.child.stdin.write(json.dumps(data, ensure_ascii=False).encode() + b"\n")
        self.child.stdin.flush()
        raw = self.child.stdout.readline()
        if not raw:
            raise RuntimeError("Markdown probe terminated")
        return json.loads(raw)

    def __exit__(self, *args):
        if self.child.poll() is None:
            self.child.stdin.close()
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
        for case, data in stream:
            if deadline:
                deadline()
            try:
                answers = {k: probe.request(data) for k, probe in drivers.items()}
            except (RuntimeError, BrokenPipeError) as error:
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


def diff(run, quick=False, ci=False):
    exe = example(run, "md_probe")
    result = compare(
        public(128 if ci else 16, 128 if ci else 32, quick), {"reference": exe}, run.remaining
    )
    result.update(program=digest(exe), engine="reference")
    save_report(RESULTS / "reference.json", result)
    print({k: v if k != "failures" else len(v) for k, v in result.items()})
    if result["failures"]:
        raise ValueError(f"Non-equivalent projections: {result['failures'][:4]}")
    ensure_budget()
