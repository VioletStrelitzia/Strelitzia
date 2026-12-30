"""Build and verify a fresh Linux startup profile. Use --publish to update dist."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path

import native_order

ROOT = Path(__file__).resolve().parents[1]


def digest(binary):
    with binary.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest()


def text_digest(binary):
    # Only the page list changes during refinement. It lives outside .text.
    rows = subprocess.check_output(
        ["readelf", "-SW", binary], text=True, env=dict(os.environ, LC_ALL="C")
    )
    match = re.search(r"\]\s+\.text\s+PROGBITS\s+\w+\s+(\w+)\s+(\w+)", rows)
    if not match:
        raise ValueError("Missing text section")
    offset, length = (int(v, 16) for v in match.groups())
    with binary.open("rb") as f:
        f.seek(offset)
        section = f.read(length)
    if not section or len(section) != length:
        raise ValueError("Truncated text section")
    return hashlib.sha256(section).hexdigest()


def program_copy(binary, tmp):
    path = Path(tmp) / "violet"
    subprocess.run(
        [
            "dd",
            f"if={binary}",
            f"of={path}",
            "bs=4096",
            "iflag=fullblock",
            "conv=fsync",
            "status=none",
        ],
        check=True,
    )
    if digest(binary) != digest(path):
        raise ValueError("Bad profiling copy")
    path.chmod(0o755)
    os.link(binary.with_suffix(".debug"), path.with_suffix(".debug"))
    return path


def train(edition, publish, supplement=False):
    os.chdir(ROOT)
    target = Path(os.environ.get("CARGO_TARGET_DIR", "target")).resolve()
    binary = target / "release/violet"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), VIOLET_EDITION=edition)
    env.pop("VIOLET_EXPECT_TEXT", None)
    (ROOT / "target/qa").mkdir(parents=True, exist_ok=True)

    def link(profile=None, *, final=False):
        flags = ["profiled", profile] if profile else ["packed"]
        subprocess.run(
            ["sh", "tools/verify", *flags],
            env=dict(
                env,
                VIOLET_LINK_ONLY="0" if final else "1",
                VIOLET_PUBLISH="1" if final and publish else "0",
            ),
            check=True,
        )
        return digest(binary)

    def measure(marker, image=binary, **flags):
        # A stale comparison or alternative workload would spoil the profile.
        keep = {"VIOLET_GL", "VIOLET_SYSTEM_GPU", "VIOLET_FONT_CACHE"}
        base = {
            k: v for k, v in env.items() if not k.startswith("VIOLET_") or k in keep
        }
        log = subprocess.check_output(
            ["sh", "tools/wayland"],
            text=True,
            env=dict(base, VIOLET_BINARY=str(image), **flags),
        )
        print(log, end="", flush=True)
        (path,) = [
            s.removeprefix(marker) for s in log.splitlines() if s.startswith(marker)
        ]
        directory = Path(path)
        if (
            directory.parent != ROOT / "target"
            or not re.fullmatch(r"bench-[a-zA-Z0-9]{6}", directory.name)
            or directory.resolve() != directory
        ):
            raise ValueError("Unexpected profile directory")
        return directory

    first = link()
    training = measure("Training directory ", VIOLET_TRAIN="1")
    subprocess.run(["node", "tools/startup-order.mjs", binary, training], check=True)
    ordered = link(training)
    extra = None
    if supplement:

        def observations(image, previous, n):
            return measure(
                "Refined profile ",
                image,
                VIOLET_REFINE=str(previous),
                VIOLET_LAYOUT_ROUNDS=str(n),
            )

        a = observations(binary, training, 16)
        with tempfile.TemporaryDirectory(dir=binary.parent) as tmp:
            b = observations(program_copy(binary, tmp), training, 24)
        previous = a / "extended"
        native_order.extend(binary, training, training, [a, b], previous)
        extra = {"ordered_before_extension": ordered, "samples": [a.name, b.name]}
        ordered = link(previous)
        with tempfile.TemporaryDirectory(dir=binary.parent) as tmp:
            refined = observations(program_copy(binary, tmp), previous, 12)
        native_order.refresh(binary, refined)
    else:
        refined = measure("Refined profile ", VIOLET_REFINE=str(training))
    code = text_digest(binary)
    env["VIOLET_EXPECT_TEXT"] = code
    final = link(refined, final=True)
    report = {
        "edition": edition,
        "training": training.name,
        "refined": refined.name,
        "sha256": {"packed": first, "ordered": ordered, "refined": final, "text": code},
    }
    if extra:
        report["native_coverage"] = extra
    if publish:
        filename = "violet-lite" if edition == "lite" else "violet"
        report["sha256"]["published"] = digest(ROOT / "dist" / filename)
    with (refined / "training.json").open("x") as output:
        json.dump(report, output, indent=2)
        output.write("\n")
    print(json.dumps(report), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--edition", choices=["full", "lite"], default="full")
    parser.add_argument("--publish", action="store_true")
    parser.add_argument(
        "--native-order",
        action="store_true",
        help="Supplement the call order with repeated native page observations and one extra link",
    )
    parser.add_argument("--check-text", type=Path, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.check_text:
        if text_digest(args.check_text) != os.environ["VIOLET_EXPECT_TEXT"]:
            raise SystemExit(
                "Code changed after refinement. Do not publish. Retrain from this build."
            )
    else:
        train(args.edition, args.publish, args.native_order)
