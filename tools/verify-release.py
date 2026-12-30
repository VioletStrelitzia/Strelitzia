"""Verify a complete local Violet release without installing or launching a program."""

import argparse
import hashlib
import json
import re
import runpy
import tarfile
import tomllib
import zipfile
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"][
    "package"
]["version"]
STEM = f"Violet-{VERSION}"


def digest(stream):
    h = hashlib.sha256()
    length = 0
    while chunk := stream.read(1 << 20):
        length += len(chunk)
        h.update(chunk)
    return {"bytes": length, "sha256": h.hexdigest()}


def file_record(f):
    if f.is_symlink() or not f.is_file():
        raise ValueError(f"Missing or linked release file: {f.name}")
    with f.open("rb") as source:
        return digest(source)


def load_checksums(directory, prefix):
    path = directory / (prefix + "-SHA256SUMS.txt")
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Missing checksum list: {prefix}")
    checks = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        entry = re.fullmatch(r"([a-f0-9]{64})  ([A-Za-z0-9._-]+)", line)
        if not entry or not (
            entry[2] == prefix or entry[2].startswith((prefix + "-", prefix + "."))
        ):
            raise ValueError(f"Unexpected filename in {path.name}")
        if entry[2] in checks:
            raise ValueError(f"Duplicate entry: {entry[2]}")
        checks[entry[2]] = entry[1]
    return checks


def tar_members(file, prefix, capture=()):
    records, contents = {}, {}
    with tarfile.open(file, "r|*") as bundle:
        for item in bundle:
            name = item.name.removeprefix(prefix + "/")
            parts = PurePosixPath(name).parts
            if (
                name == item.name
                or not parts
                or ".." in parts
                or name.startswith("/")
                or "\\" in name
                or name in records
                or not item.isfile()
            ):
                raise ValueError(f"Unexpected entry in {file.name}")
            with bundle.extractfile(item) as f:
                if name in capture:
                    if item.size > 8 << 20:
                        raise ValueError("Oversized verification record")
                    raw = f.read()
                    contents[name] = json.loads(raw)
                    records[name] = {
                        "bytes": len(raw),
                        "sha256": hashlib.sha256(raw).hexdigest(),
                    }
                else:
                    records[name] = digest(f)
    return records, contents


def windows_members(file):
    result = {}
    with zipfile.ZipFile(file) as bundle:
        for item in bundle.infolist():
            if item.filename in result or item.is_dir():
                raise ValueError(f"Unexpected entry in {file.name}")
            with bundle.open(item) as stream:
                result[item.filename] = digest(stream)
    return result


def verify_workstation(report, source, files):
    """Tie the actual measurements to this pair of Linux delivery images."""
    linux = STEM + "-linux-x64"
    qa = report["qa"]
    full, lite = files[linux], files[linux + "-lite"]
    if (
        report["version"] != VERSION
        or report["images"]["current"] != full
        or qa["images"] != {"full": full, "lite": lite}
        or report["controls"]["lite-confirmation"]["images"]
        != {"baseline": full, "current": lite}
    ):
        raise ValueError("Measured Linux editions differ from this release")
    delivery = qa["linux_delivery"]
    packages = {k: v for k, v in files.items() if k.startswith(linux)}
    if (
        packages.pop(linux + "-SHA256SUMS.txt") != delivery["manifest"]
        or packages != delivery["packages"]
    ):
        raise ValueError("Measured Linux packages do not match")
    inputs = qa["source_check"]["inputs"]
    if (
        not {"Cargo.lock", "Cargo.toml", "tools/verify", "tools/gpui.patch"}
        <= inputs.keys()
        or any(
            inputs.get(k) != v
            for k, v in source.items()
            if k.startswith(("crates/", "assets/", "modules/"))
        )
        or any(source.get(k) != v for k, v in inputs.items())
    ):
        raise ValueError("Linux build inputs do not match the source archive")

    # Re-evaluate the published thresholds using the verifier's own rules,
    # without executing anything from the archive or starting a GUI.
    verify_samples = runpy.run_path(str(ROOT / "benchmarks/scorecard.py"))[
        "verify_samples"
    ]
    verify_samples(report)
    for control in report["controls"].values():
        verify_samples(control)
    rules = runpy.run_path(str(ROOT / "benchmarks/acceptance.py"))
    rules["verify_order"](report["runs"])
    if rules["evaluate"](report) != report["acceptance"]:
        raise ValueError("Linux benchmark scorecard mismatch")
    soak = report["long_sessions"]["release"]
    if (
        soak["sha256"] != full["sha256"]
        or [r["tabs"] for r in soak["runs"]] != [50, 100]
        or soak["runs"][1]["edit_seconds"] < 7200
        or any(
            not r["passed"]
            or r["verified_files"] != r["tabs"]
            or not r["cycles"]
            or r["restored"] != r["cycles"] + 2
            for r in soak["runs"]
        )
    ):
        raise ValueError("Incomplete Linux session checks")


def verify_reproduction(report, layout, platform, programs):
    """Bind replay results to the actual payloads, not just a version number."""
    if (
        report["platform"] != platform
        or report["layout_sha256"] != layout["sha256"]
        or report["matched"] != 4
        or len(programs) != 4
        or report["files"] != programs
    ):
        raise ValueError(f"{platform} reproduction record mismatch")


def verify_windows_observations(proof, source):
    """Recreate the Wine probe CSV, then independently recompute its summaries."""
    data = proof["probe_reporting"]
    path = "tools/windows/startup.py"
    if source[path]["sha256"] != data["collector_sha256"] or set(data["runs"]) != {
        "Full",
        "Lite",
    }:
        raise ValueError("Unexpected probe collector or editions")
    collector = runpy.run_path(str(ROOT / path))
    columns = collector["COLUMNS"]
    for title, observation in data["runs"].items():
        expected = {
            "edition": title,
            "probe": proof["probe"],
            "program": proof["editions"][title]["exe"],
        }
        imported = observation["imported"]
        if (
            observation["exit"] != 0
            or observation["executed"] != expected
            or imported["runtime"] != "wine"
            or imported["launched"] is not None
        ):
            raise ValueError("Incorrect identity or runtime for probe observations")
        # The published Wine fixtures are unquoted numeric rows with LF endings.
        lines = [",".join(columns)]
        for row in imported["samples"]:
            lines.append(",".join(str(row[key]) for key in columns))
        raw = ("\n".join(lines) + "\n").encode("ascii")
        if hashlib.sha256(raw).hexdigest() != imported["csv_sha256"]:
            raise ValueError("Windows probe CSV mismatch")
        rebuilt = collector["summarize"](
            collector["decode"](raw), imported["rounds"], len(imported["stage_ms"]) > 1
        )
        if any(
            imported[key] != value
            for key, value in json.loads(json.dumps(rebuilt)).items()
        ):
            raise ValueError("Windows probe statistics mismatch")


def verify(directory):
    manifest_name = STEM + "-manifest.json"
    manifest_path = directory / manifest_name
    expected = load_checksums(directory, STEM)
    if file_record(manifest_path)["sha256"] != expected.pop(manifest_name):
        raise ValueError("Release manifest checksum mismatch")
    manifest = json.loads(manifest_path.read_bytes())
    files = manifest["files"]
    if manifest["version"] != VERSION or files.keys() != expected.keys():
        raise ValueError("Release inventory does not match the top-level checksum list")
    for name, value in expected.items():
        observed = file_record(directory / name)
        if observed != files[name] or observed["sha256"] != value:
            raise ValueError(f"Release file mismatch: {name}")
    linux, windows = (f"{STEM}-{platform}-x64" for platform in ("linux", "windows"))
    for prefix, count in [(linux, 7), (windows, 2), (windows + "-lite", 4)]:
        group = load_checksums(directory, prefix)
        if len(group) != count or any(expected.get(k) != v for k, v in group.items()):
            raise ValueError(f"Wrong platform list: {prefix}")
    for platform in [linux, windows]:
        for kind in ["ssh", "trajectory"]:
            if f"{platform}-lite-{kind}.vmod" not in files:
                raise ValueError(f"Missing {kind} module for {platform}")
    (win_data,) = [
        n
        for n in manifest["source"]
        if n.startswith("docs/measurements/")
        and n.endswith(f"-windows-x64-{VERSION}.json")
    ]
    (linux_data,) = [
        n
        for n in manifest["source"]
        if n.startswith("docs/measurements/")
        and n.endswith(f"-workstation-{VERSION}.json")
    ]
    source, retrieved = tar_members(
        directory / (STEM + "-source.tar.gz"), STEM, [win_data, linux_data]
    )
    if source != manifest["source"]:
        raise ValueError("Source snapshot mismatch")
    verify_workstation(retrieved[linux_data], source, files)
    pressure = retrieved[linux_data]["cache_pressure"]
    summarize = runpy.run_path(str(ROOT / "benchmarks/cache_budget.py"))["summarize"]
    if pressure["sha256"] != files[linux]["sha256"] or pressure["summary"] != summarize(
        pressure["records"], files[linux]["sha256"]
    ):
        raise ValueError("Cache pressure evidence does not match the released program")
    proof = retrieved[win_data]
    verify_windows_observations(proof, source)
    if proof["lock"] != source["Cargo.lock"]:
        raise ValueError("Windows package lock differs from the source release")
    profiles, trained = tar_members(
        directory / (STEM + "-startup.tar.gz"),
        STEM,
        ["profiles/full/training.json", "profiles/lite/training.json"],
    )
    if profiles != manifest["profiles"]:
        raise ValueError("Startup archive mismatch")
    for title in ("Full", "Lite"):
        suffix = "" if title == "Full" else "-lite"
        filename = linux + suffix
        training = trained.get(f"profiles/{title.lower()}/training.json")
        if not training:
            raise ValueError(f"Missing {title} startup training record")
        if (
            training["edition"] != title.lower()
            or training["sha256"]["published"] != expected[filename]
        ):
            raise ValueError("Program and startup profile do not match")
        entries, _ = tar_members(directory / (filename + ".tar.xz"), "Violet")
        if (
            entries["violet"] != files[filename]
            or entries["ThirdPartyNotices.txt"]
            != files[linux + "-ThirdPartyNotices.txt"]
            or entries["Fonts-OFL.txt"] != source["assets/fonts/OFL.txt"]
            or sum(k.startswith("Examples/") for k in entries) != 8
            or len(entries) != 12
        ):
            raise ValueError(f"Unexpected Linux {title} payload")
        release = proof["editions"][title]
        zipped = windows_members(directory / (windows + suffix + ".zip"))
        if (
            zipped != release["zip_members"]
            or zipped["Violet/Violet.exe"] != release["exe"]
        ):
            raise ValueError(f"Unexpected Windows {title} payload")
        if any(files.get(k) != v for k, v in release["packages"].items()):
            raise ValueError(f"Unverified Windows {title} package")
    layout = source["tools/release-layout.json"]
    linux_inputs = {
        linux + suffix: files[linux + suffix]
        for suffix in ("", "-lite", "-lite-ssh.vmod", "-lite-trajectory.vmod")
    }
    windows_inputs = {
        windows + ".exe": proof["editions"]["Full"]["exe"],
        windows + "-lite.exe": proof["editions"]["Lite"]["exe"],
        **{
            windows + "-lite-" + name + ".vmod": files[
                windows + "-lite-" + name + ".vmod"
            ]
            for name in ("ssh", "trajectory")
        },
    }
    verify_reproduction(
        retrieved[linux_data]["qa"]["reproduction"], layout, "linux", linux_inputs
    )
    verify_reproduction(proof["reproduction"], layout, "windows", windows_inputs)
    if files[windows + "-probe.exe"] != proof["probe"]:
        raise ValueError("Wrong Windows probe")
    print(
        f"Violet {VERSION}: verified {len(files)} assets, {len(source)} sources and {len(profiles)} profile files"
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, nargs="?", default=ROOT / "dist")
    verify(parser.parse_args().directory)
