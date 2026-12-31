"""Verify local Strelitzia packages or the Violet 0.2.0 baseline without installing or launching a program."""

import argparse
import hashlib
import json
import re
import runpy
import struct
import tarfile
import zipfile
from pathlib import Path, PurePosixPath

from release_id import ORIGINAL, ROOT, STEM, VERSION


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


def icon_frames(ico):
    """Read the ICO entries shared by the desktop, both executables and setup."""
    sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
    start = 6 + 16 * len(sizes)
    if len(ico) < start or struct.unpack_from("<HHH", ico) != (0, 1, len(sizes)):
        raise ValueError("Expected a multi-size Windows icon")
    frames = {}
    for i in range(len(sizes)):
        width, height, count, offset = struct.unpack_from("<BB6xII", ico, 6 + i * 16)
        if width != height or offset < start or not count or offset + count > len(ico):
            raise ValueError("Invalid Windows icon entry")
        frames[width or 256] = ico[offset : offset + count]
    if sorted(frames) != list(sizes):
        raise ValueError("Missing Windows icon size")
    return frames


def verify_artwork(path, source):
    prefix = path.stem + "/"
    with zipfile.ZipFile(path) as bundle:
        names = bundle.namelist()
        if len(set(names)) != len(names) or not all(n.startswith(prefix) for n in names):
            raise ValueError("Invalid artwork member list")
        data = {n.removeprefix(prefix): bundle.read(n) for n in names}
    checks = data.pop("SHA256SUMS.txt").decode("ascii")
    if checks != "".join(
        f"{hashlib.sha256(data[n]).hexdigest()}  {n}\n" for n in sorted(data)
    ):
        raise ValueError("Artwork checksum list mismatch")
    mapping = {
        "logo/Strelitzia.ico": "assets/violet.ico",
        "logo/Strelitzia-desktop.svg": "assets/violet.svg",
        "logo/Strelitzia-desktop.png": "assets/brand/strelitzia.png",
        "ui/controls.svg": "assets/brand/controls.svg",
        "ui/StrelitziaSymbols.ttf": "assets/brand/StrelitziaSymbols.ttf",
        "design/f-plus.svg": "docs/brand/f-plus.svg",
        "design/f-plus.png": "docs/brand/f-plus.png",
        "concepts/comparison.svg": "docs/brand/concepts.svg",
        "concepts/comparison.png": "docs/brand/concepts.png",
    }
    folders = {
        "logo": "assets/brand", "ui": "assets/brand", "concepts": "assets/brand/concepts",
        "design": "docs/brand", "screenshots": "docs/brand", "themes": "assets/themes",
    }
    required = set(mapping) | {"logo/strelitzia.svg", "logo/strelitzia-small.svg",
        "logo/strelitzia-symbolic.svg", "logo/strelitzia-wordmark.svg", "README.txt"}
    # Older release snapshots predate the compact y/ mark.
    compact = []
    if "assets/brand/strelitzia-b3-dark.svg" in source:
        compact = ["logo/strelitzia-b3-dark.svg", "logo/strelitzia-b3-light.svg"]
        required.update(compact)
        required.update({"design/identity.md", "design/anatomy.svg", "design/anatomy.png",
                         "design/dual-marks.png", "design/flight-angles.png", "design/controls.png"})
        required.update(f"logo/{PurePosixPath(k).name}" for k in source
                        if k.startswith("assets/brand/strelitzia-b3-") and k.endswith(".svg"))
    if "assets/brand/strelitzia-papercut.svg" in source:
        required.update({"logo/strelitzia-papercut.svg", "logo/strelitzia-papercut-white.svg",
                         "design/paper-crane.png", "design/paper-crane.svg", "design/k1-studies.png",
                         "design/feather-studies.png", "design/beak-studies.png"})
    if not required.issubset(data):
        raise ValueError("Missing desktop artwork")
    for name, payload in data.items():
        if name == "LICENSE":
            if hashlib.sha256(payload).hexdigest() != source["LICENSE"]["sha256"]:
                raise ValueError("Project license mismatch")
            continue
        if name == "README.txt":
            continue
        folder, filename = name.split("/", 1)
        ref = mapping.get(name, f"{folders[folder]}/{filename}")
        if hashlib.sha256(payload).hexdigest() != source[ref]["sha256"]:
            raise ValueError(f"Artwork differs from source: {name}")
    frames = icon_frames(data["logo/Strelitzia.ico"])
    if frames[256] != data["logo/Strelitzia-desktop.png"]:
        raise ValueError("Windows and Linux desktop icons differ")
    return [data["logo/strelitzia.svg"], data["logo/strelitzia-small.svg"],
            data["ui/StrelitziaSymbols.ttf"], *(data[k] for k in compact)], frames


def verify_desktop(directory, manifest, linux, windows):
    """A design release ships an ordinary link and no startup experiments."""
    files = manifest["files"]
    source, _ = tar_members(directory / (STEM + "-source.tar.gz"), STEM)
    if source != manifest["source"] or not {
        "Cargo.lock", "Cargo.toml", "assets/violet.svg", "assets/violet.ico",
        "assets/brand/strelitzia.svg", "tools/install-desktop.sh",
    }.issubset(source):
        raise ValueError("Source snapshot mismatch")
    brand = STEM + "-brand.zip"
    marks, frames = [], {}
    if brand in files:
        marks, frames = verify_artwork(directory / brand, source)
    runners = {
        "runners/" + PurePosixPath(n).name: record
        for n, record in source.items()
        if n.startswith("crates/violet-modules/runners/") and n.endswith(".vmod")
    }
    recipes = []
    if runners:
        name = STEM + "-runners.zip"
        expected = {**runners, "runners/LICENSE.txt": source["LICENSE"]}
        if name not in files or windows_members(directory / name) != expected:
            raise ValueError("Offline language packages differ from source")
        with zipfile.ZipFile(directory / name) as modules:
            recipes = [modules.read(member) for member in runners]
    for suffix in ("", "-lite"):
        name = linux + suffix
        entries, _ = tar_members(directory / (name + ".tar.xz"), "Strelitzia")
        if entries.get("violet") != files[name]:
            raise ValueError(f"Wrong executable in {name}")
        for member, origin in [("violet.svg", "assets/violet.svg"),
                               ("install-desktop.sh", "tools/install-desktop.sh"),
                               ("README.txt", "tools/linux.txt"),
                               ("Fonts-OFL.txt", "assets/fonts/OFL.txt")]:
            if entries.get(member) != source[origin]:
                raise ValueError(f"Wrong {member} in {name}")
        if entries.get("ThirdPartyNotices.txt") != files[linux + "-ThirdPartyNotices.txt"]:
            raise ValueError("Linux license text mismatch")
        win = windows + suffix
        bundle = windows_members(directory / (win + ".zip"))
        if not {"Strelitzia/Violet.exe", "Strelitzia/README.txt",
                "Strelitzia/Fonts-OFL.txt", "Strelitzia/ThirdPartyNotices.txt"}.issubset(bundle):
            raise ValueError(f"Missing Windows application or documentation in {win}")
        if bundle["Strelitzia/Fonts-OFL.txt"] != source["assets/fonts/OFL.txt"]:
            raise ValueError("Incorrect Windows font license")
        for filename in ("Golden-angle.epub", "Golden-angle-en.epub", "Spiral-study.pdf", "Angles.xlsx"):
            sample = "docs/example/Spiral/" + filename
            if sample in source and (entries.get("Examples/" + filename) != source[sample]
                                     or bundle.get("Strelitzia/Examples/" + filename) != source[sample]):
                raise ValueError(f"Missing or changed example: {filename}")
        for platform, executable in [(linux, name), (windows, win)]:
            if platform == linux:
                data = (directory / name).read_bytes()
                if not data.startswith(b"\x7fELF"):
                    raise ValueError("Wrong Linux image")
            else:
                with zipfile.ZipFile(directory / (win + ".zip")) as z:
                    data = z.read("Strelitzia/Violet.exe")
                if not data.startswith(b"MZ") or "Strelitzia".encode("utf-16le") not in data:
                    raise ValueError(f"Wrong Windows image in {executable}")
                setup = (directory / (win + "-setup.exe")).read_bytes()
                if not setup.startswith(b"MZ"):
                    raise ValueError("Invalid Windows installer")
                for px, frame in frames.items():
                    if frame not in data or frame not in setup:
                        raise ValueError(f"Missing {px}px icon in {win} or its installer")
            if any(mark not in data for mark in marks):
                raise ValueError(f"Embedded artwork differs from brand kit in {executable}")
            if any(recipe not in data for recipe in recipes):
                raise ValueError(f"Language package differs from {executable}")
            if suffix:
                for kind in ["trajectory","ssh"]:
                    module = directory / (platform + "-lite-" + kind + ".vmod")
                    if not module.stat().st_size or module.stat().st_size > 32 << 20:
                        raise ValueError(f"Invalid module {module.name}")
    print(f"Strelitzia {VERSION} verified {len(files)} assets and {len(source)} source files")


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
    if VERSION != "0.2.0":
        return verify_desktop(directory, manifest, linux, windows)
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
    parser.add_argument("--baseline", action="store_true", help="Verify the sealed Violet 0.2.0 baseline")
    args = parser.parse_args()
    if args.baseline:
        VERSION = "0.2.0"
        STEM = "Violet-0.2.0"
    elif (STEM != ORIGINAL and not (args.directory / (STEM + "-manifest.json")).exists()
          and (args.directory / (ORIGINAL + "-manifest.json")).is_file()):
        STEM = ORIGINAL
    verify(args.directory)
