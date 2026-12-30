"""Run the workstation acceptance series sequentially in isolated Weston sessions."""

import argparse
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

import acceptance
import scorecard

ROOT = Path(__file__).resolve().parents[1]
ONLY_EMPTY = {"STARTUP_TASK": "empty"}
PIXELS = dict(ONLY_EMPTY, PRESENT=1, VISIBLE=1, ROUNDS=12)
GROUPS = {
    "startup": {
        "warm50": {"ROUNDS": 50},
        "cold50": {"ROUNDS": 50, "COLD_COPY": 1},
        "fresh6": dict(ONLY_EMPTY, FRESH_CACHE_HOME=1, COLD_COPY=1, ROUNDS=6),
        "visibleW": PIXELS,
        "visibleC": dict(PIXELS, COLD_COPY=1),
    },
    "editing": {
        "editA": {"CONTINUOUS": "notes", "BURST_MS": 1},
        "editB": {"CONTINUOUS": "notes", "REVERSE": 1},
        "keysA": {"CONTINUOUS": 1, "BURST_MS": 1},
        "keysB": {"CONTINUOUS": 1, "REVERSE": 1},
        "tabs": {
            "MD_TABS": 6000,
            "REVISIT": 1,
            "TAB_INPUT": 1,
            "VARIED": 1,
            "ROUNDS": 4,
        },
        "scrollA": {"VIEWPORT": 1},
        "scrollB": {"VIEWPORT": 1, "REVERSE": 1},
        "mathScroll": {"VIEWPORT": "math"},
    },
    "trajectory": {
        "traces": {"TRACE_VIEW": 1, "TRACE_LONG": 1, "ROUNDS": 4},
        "varied": {
            "TRACE_VIEW": 1,
            "TRACE_LONG": 1,
            "TRACE_ONLY_LONG": 1,
            "TRACE_VARIED": 1,
            "ROUNDS": 4,
        },
    },
}
MARKER = re.compile(
    r"^(?:Results|Viewport|Markdown tabs|Trace views|Continuous results) (.+)$",
    re.MULTILINE,
)


def observation(log):
    (name,) = MARKER.findall(log.read_text(encoding="utf-8", errors="replace"))
    where = Path(name)
    if (
        where.parent != ROOT / "target"
        or where.resolve() != where
        or not re.fullmatch(r"bench-[a-zA-Z0-9]{6}", where.name)
    ):
        raise ValueError(f"Unexpected observation directory in {log.name}")
    return where


def run(args):
    programs = {
        "current": args.current.resolve(strict=True),
        "baseline": args.baseline.resolve(strict=True),
    }
    images = {k: scorecard.image(p) for k, p in programs.items()}
    if images["current"] == images["baseline"]:
        raise ValueError("Select two different builds")
    env = {k: v for k, v in os.environ.items() if not k.startswith("VIOLET_")}
    env.update(
        VIOLET_GL="1",
        VIOLET_EPHEMERAL_FIXTURES="1",
        VIOLET_BINARY=str(programs["current"]),
        VIOLET_COMPARE=str(programs["baseline"]),
    )
    if args.out is None:
        parent = ROOT / "target/qa"
        parent.mkdir(parents=True, exist_ok=True)
        out = Path(tempfile.mkdtemp(prefix="workstation-", dir=parent))
    else:
        out = args.out.resolve()
        out.mkdir(parents=True, exist_ok=True)
    print(f"Logs and summary in {out}", flush=True)
    todo = {
        case: spec
        for group, tasks in GROUPS.items()
        if args.group in ("all", group)
        for case, spec in tasks.items()
    }
    logs = {case: out / f"{args.prefix}-{case}.way" for case in todo}
    report = out / f"{args.prefix}-{args.group}.json"
    if report.exists() or any(p.exists() for p in logs.values()):
        raise FileExistsError("Choose a fresh output folder or a new prefix")
    paths = []
    for case, spec in todo.items():
        print(f"Starting {case}", flush=True)
        switches = {"VIOLET_" + key: str(v) for key, v in spec.items()}
        with logs[case].open("xb") as sink:
            subprocess.run(
                ["sh", "tools/wayland"],
                env={**env, **switches},
                cwd=ROOT,
                stdout=sink,
                stderr=subprocess.STDOUT,
                check=True,
            )
        paths.append(observation(logs[case]))
        print(f"Completed {case} in {paths[-1].name}", flush=True)
    results = scorecard.combine(paths, images)
    if args.group == "all":
        acceptance.verify_order(results["runs"])
        results["acceptance"] = acceptance.evaluate(results)
    with report.open("x", encoding="utf-8") as output:
        json.dump(
            results, output, ensure_ascii=False, separators=(",", ":"), allow_nan=False
        )
        output.write("\n")
    print(f"Saved {report}", flush=True)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--current", type=Path, default=ROOT / "dist/violet")
    cli.add_argument(
        "--baseline", type=Path, default=ROOT / "dist/Violet-0.1.2-linux-x64"
    )
    cli.add_argument("--group", choices=["all", *GROUPS], default="all")
    cli.add_argument("--out", type=Path)
    cli.add_argument("--prefix", default="accept")
    args = cli.parse_args()
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", args.prefix):
        cli.error("Expected a simple run label")
    run(args)
