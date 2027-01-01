"""Non-publishing developer entry point. See docs/engineering/development.md."""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
from lab.build import (
    ROOT,
    TARGET,
    Run,
    affected,
    baseline,
    changes,
    digest,
    environment,
    git,
    pin,
    save_report,
    source_id,
    space,
)

AREAS = (
    "reader",
    "search",
    "edit",
    "trace",
    "data",
    "workbench",
    "app",
    "docs",
    "lab",
    "markdown",
)
LAB = TARGET / "lab"


def contracts(run, areas, full):
    run.run("format", "cargo", "fmt", "--all", "--", "--check")
    if areas & {"lab", "docs"}:
        run.run("documentation", sys.executable, "-B", "tools/dev.py", "docs-check")
    if "lab" in areas:
        run.run(
            "measurement contracts",
            sys.executable,
            "-B",
            "-m",
            "unittest",
            "discover",
            "-s",
            "benchmarks",
            "-p",
            "test_*.py",
        )
        run.run(
            "driver contracts",
            "node",
            "--test",
            *sorted(ROOT.glob("benchmarks/*.test.mjs")),
        )
    base = ["cargo", "test", "--locked", "--offline", "-q"]
    for pkg, required, case in [
        ("core", {"edit", "app"}, ""),
        ("workbench", {"reader", "workbench", "app"}, ""),
        ("reader", {"reader", "app"}, ""),
        ("workspace", {"search"}, "review::"),
        ("document", {"data"}, "data::"),
        ("document", {"trace"}, "trajectory::"),
    ]:
        if areas & required and (ROOT / f"crates/violet-{pkg}").is_dir():
            run.run(
                f"{pkg} contracts",
                *base,
                "-p",
                f"violet-{pkg}",
                "--lib",
                *(["--no-default-features"] if pkg == "workspace" else []),
                *([case] if case else []),
            )
    if "markdown" in areas:
        from lab import markdown

        run.run(
            "block and native contracts",
            *base,
            "-p",
            "violet-markdown",
            "-p",
            "violet-markdown-native",
            "--lib",
        )
        for engine in ("reference", "native"):
            run.run(
                "document " + engine,
                *base,
                "-p",
                "violet-document",
                "--no-default-features",
                "--features",
                "trajectory,md-" + engine,
                "--lib",
                "--test",
                "frozen",
            )
        markdown.diff(run, quick=True)
    if full and areas & {
        "reader",
        "workbench",
        "app",
        "search",
        "data",
        "trace",
        "edit",
    }:
        # The GUI executable has a separate harness. One target, never another release build.
        run.run("application contracts", *base, "-p", "violet-app", "--bin", "violet")


def verification(args):
    run = Run(args.seconds)
    files = changes()
    areas = {args.area} if args.area and args.area != "startup" else affected(files)
    if args.command == "probe":
        areas = {args.area or "startup"}
    desktop = args.command in ("prepare", "probe") or (
        args.command == "check" and bool(areas - {"docs", "lab"})
    )
    case = next(
        (i for i in AREAS[:5] if i in areas),
        "startup" if "startup" in areas else "edit",
    )
    if "markdown" in areas:
        case = "markdown"
    print("Checks for", ", ".join(sorted(areas)), "·", len(files), "changed files")
    if args.plan:
        print("Desktop:", case if desktop else "none", "· budget", args.seconds, "seconds")
        return
    result = {
        "areas": sorted(areas),
        "command": args.command,
        "stages": run.stages,
        "status": "incomplete",
        "head": git("rev-parse", "HEAD").decode().strip(),
    }
    try:
        if desktop:
            before = space()
            result["cache_before"] = before["cache_bytes"]
            if before["status"] == "over":
                raise RuntimeError(
                    "Developer caches exceed 8 GiB. Inspect tools/dev.py space first."
                )
            if before["status"] == "warn":
                print(
                    "Developer caches exceed 7 GiB. Review tools/dev.py space before large builds."
                )
        if args.command in ("quick", "check"):
            contracts(run, areas, desktop)
        if desktop:
            state = source_id()
            image = run.build()
            info = {"source": state, "profile": run.profile, "sha256": digest(image)}
            result["image"] = info
            prev = baseline(info["sha256"], run.profile) if args.command != "prepare" else None
            if prev:
                result["baseline_sha256"] = digest(prev)
            observation = run.desktop(image, case, prev)
            result["desktop"] = observation
            if observation.get("accesses"):
                save_report(LAB / "access.json", observation["accesses"])
            if not prev:
                print("No matched pair. This run establishes a reference only.")
                if args.command == "probe":
                    raise TimeoutError(
                        "No distinct matching baseline. Use prepare before making changes."
                    )
            if source_id() != state or digest(image) != info["sha256"]:
                raise ValueError("Sources or program changed during check")
            print(json.dumps(observation, ensure_ascii=False))
            signal = observation.get("paired", observation).get("signal", "unpaired")
            if args.command != "probe" and signal not in (
                "possible slowdown",
                "inconclusive",
            ):
                pin(image, info)
        if desktop:
            after = space()
            result["cache_after"] = after["cache_bytes"]
            if after["status"] == "over":
                raise RuntimeError(
                    "Cache budget exceeded. Run tools/dev.py space for safe candidates."
                )
        run.remaining()
        result["status"] = "passed"
        if desktop:
            result["performance"] = signal
            if result["performance"] == "possible slowdown":
                print("Review the paired signal before promoting a new baseline.")
    except TimeoutError:
        raise
    except (subprocess.SubprocessError, OSError, RuntimeError, ValueError):
        result["status"] = "failed"
        raise
    finally:
        result["seconds"] = round(time.monotonic() - run.start, 3)
        save_report(LAB / "last.json", result)
        print(result["status"], result["seconds"], "s · target/lab/last.json")


def markdown_commands(sub):
    sub.add_parser("md-replay")
    vault = sub.add_parser(
        "md-vault", help="Isolated desktop check of real Markdown copies on Linux"
    )
    vault.add_argument("--current", type=Path, required=True)
    vault.add_argument("--baseline", type=Path)
    vault.add_argument(
        "--fixed-intervals",
        action="store_true",
        help="Use fixed event delays instead of cycling through a set of delays",
    )
    profile = sub.add_parser("md-profile", help="Bounded Markdown phase and allocation probe")
    profile.add_argument("--cpu", type=int, help="Linux logical CPU for the probes")
    profile.add_argument("--pairs", type=int, choices=(2, 4), default=2)
    profile.add_argument(
        "--local-vault",
        action="store_true",
        help="Measure ready private copies with aggregate counters only",
    )
    profile.add_argument(
        "--with-archived",
        action="store_true",
        help="Also time the two local probes matching the archived January baseline SHA-256s",
    )
    report = sub.add_parser("md-report")
    report.add_argument(
        "--measure",
        action="store_true",
        help="Rebuild performance probes and time independent processes",
    )
    report.add_argument(
        "--cpu", type=int, help="Pin time samples to an available Linux logical CPU"
    )
    report.add_argument(
        "--desktop", action="store_true", help="Test the two staged Linux programs under Xvfb"
    )
    report.add_argument("--render", action="store_true", help="Render after measurement")
    report.add_argument(
        "--include-local-counts",
        action="store_true",
        help="Include only audited counters from explicit local sampling",
    )
    report.add_argument(
        "--archived", action="store_true", help="Render the reviewed public evidence"
    )
    trial = sub.add_parser("md-build")
    trial.add_argument(
        "--output", type=Path, help="Parent for the two trial programs on the current host"
    )
    trial.add_argument("--verify", action="store_true")
    trial.add_argument("--import-windows", type=Path, metavar="ACTIONS_ZIP")
    trial.add_argument("--sha256", help="External digest from the Windows Actions artifact")
    sub.add_parser("md-large").add_argument(
        "--desktop",
        type=Path,
        help="Also open a 100 MiB fixture in this native trial on Linux/Xvfb",
    )
    md = sub.add_parser("md-diff")
    md.add_argument("--ci", action="store_true")
    md.add_argument("--quick", action="store_true")
    md.add_argument("--optimized", action="store_true")
    md.add_argument("--local-vault", action="store_true")
    md.add_argument(
        "--boundaries",
        action="store_true",
        help="Include multi-step edits at real Markdown boundaries with optimized probes",
    )
    md.add_argument("--minimize", metavar="PUBLIC_CASE")


def main():
    os.chdir(ROOT)
    cli = argparse.ArgumentParser(description=__doc__)
    sub = cli.add_subparsers(dest="command", required=True)
    for name in ["quick", "check", "prepare", "probe"]:
        cmd = sub.add_parser(name)
        cmd.add_argument(
            "area", nargs="?", choices=AREAS + (("startup",) if name == "probe" else ())
        )
        cmd.add_argument("--plan", action="store_true")
        cmd.add_argument("--seconds", type=int, default=420 if name == "prepare" else 120)
    markdown_commands(sub)
    sub.add_parser("space").add_argument("--trim", action="store_true")
    flow = sub.add_parser(
        "reading-flow", help="Verify PDF and EPUB round trips on a private desktop"
    )
    flow.add_argument(
        "--binary", type=Path, help="Prebuilt local host (default: current dev build)"
    )
    for name in ["doctor", "docs-check"]:
        sub.add_parser(name)
    lab = sub.add_parser("research")
    lab.add_argument(
        "--write", action="store_true", help="Regenerate the public index and dashboard"
    )
    replay = sub.add_parser("replay")
    replay.add_argument("trace", type=Path, nargs="?")
    replay.add_argument("--budget-mib", type=int, default=8)
    replay.add_argument("--history", action="store_true")
    release = sub.add_parser("release-check")
    release.add_argument("directory", type=Path)
    bench = sub.add_parser("benchmark")
    bench.add_argument("--full", action="store_true", required=True)
    bench.add_argument("--current", type=Path, required=True)
    bench.add_argument("--baseline", type=Path, required=True)
    args = cli.parse_args()
    if args.command in ("check", "quick", "probe", "prepare"):
        if args.seconds <= 0:
            cli.error("Expected a positive budget")
        verification(args)
    elif args.command in ("md-diff", "md-replay"):
        from lab import markdown

        if args.command == "md-replay":
            run = Run()
            for engine in ("reference", "native"):
                markdown.replay(run, engine)
        elif args.minimize:
            markdown.shrink(Run(), args.minimize)
        else:
            markdown.diff(
                Run(600 if args.ci else 120),
                args.quick,
                args.ci,
                args.local_vault,
                args.optimized,
                boundaries=args.boundaries,
            )
    elif args.command == "md-vault":
        from lab.md_vault import compare

        compare(Run(90), args.current, args.baseline, fixed=args.fixed_intervals)
    elif args.command == "md-profile":
        from lab.md_profile import profile

        if args.local_vault:
            if args.with_archived:
                cli.error("Archived probes use synthetic input only")
            from lab.md_profile import local_profile

            local_profile(args.cpu, args.pairs)
        else:
            profile(args.cpu, args.pairs, args.with_archived)
    elif args.command == "md-report":
        from lab.md_report import report

        report(args)
    elif args.command == "md-build":
        from lab.md_trials import TRIAL, check_host, stage_host

        directory = (args.output or TRIAL).resolve()
        host = "windows-x64" if os.name == "nt" else "linux-x64"
        if args.import_windows:
            from lab.md_trials import import_windows

            import_windows(args.import_windows, args.sha256, directory)
        elif args.verify:
            print(check_host(directory / host, host)["source_sha256"])
        else:
            stage_host(directory, host)
    elif args.command == "md-large":
        from lab.md_large import large

        large(Run(240), args.desktop)
    elif args.command == "reading-flow":
        run = Run()
        if not args.binary and space()["status"] == "over":
            raise RuntimeError("Developer caches exceed 8 GiB. Inspect tools/dev.py space first.")
        image = args.binary.resolve(strict=True) if args.binary else run.build()
        checksum = digest(image)
        flow = run.desktop(image, "reading-flow")
        if digest(image) != checksum:
            raise RuntimeError("Program changed during check")
        report = dict(flow, sha256=checksum, stages=run.stages)
        save_report(LAB / "reading-flow.json", report)
        print(json.dumps(report, ensure_ascii=False))
    elif args.command == "doctor":
        env = environment()
        for tool in (
            "rustc",
            "cargo",
            "node",
            "pdftoppm",
            "pdftotext",
            "xvfb-run",
            "xdotool",
            "xclip",
            "xauth",
        ):
            print(f"{tool:12}", shutil.which(tool, path=env["PATH"]) or "absent")
        subprocess.run(["rustc", "-V"], env=env, check=True)
        subprocess.run(
            [
                "cargo",
                "metadata",
                "--format-version",
                "1",
                "--no-deps",
                "--locked",
                "--offline",
            ],
            env=env,
            stdout=subprocess.DEVNULL,
            check=True,
        )
        baseline_file = LAB / "baseline/green/image.json"
        if baseline_file.exists():
            print(
                "Last verified dev program",
                json.loads(baseline_file.read_bytes())["sha256"],
            )
        print(json.dumps(space()))
    elif args.command == "space":
        from lab.cache import trim

        rotation = trim(args.trim)
        totals = space()
        print(json.dumps({**totals, "rotation": rotation}, indent=2))
        if totals["status"] == "over":
            raise SystemExit(2)
    elif args.command in ("docs-check", "research"):
        from lab.knowledge import verify

        verify(args.command == "research" and args.write)
    elif args.command == "replay":
        sys.path.insert(0, str(ROOT / "benchmarks"))
        from replay import run

        run(args)
    elif args.command == "benchmark":
        subprocess.run(
            [
                sys.executable,
                "-B",
                "benchmarks/workstation.py",
                "--current",
                args.current,
                "--baseline",
                args.baseline,
            ],
            env=environment(),
            check=True,
        )
    elif args.command == "release-check":
        from lab.native import gate

        gate()
        subprocess.run(
            [sys.executable, "-B", "tools/verify-release.py", args.directory],
            env=environment(),
            check=True,
        )


if __name__ == "__main__":
    try:
        main()
    except (
        RuntimeError,
        ValueError,
        OSError,
        subprocess.SubprocessError,
        KeyError,
    ) as error:
        print("Verification stopped:", error, file=sys.stderr)
        raise SystemExit(2 if isinstance(error, TimeoutError) else 1)
