"""Exercise release metadata with small, isolated source and edition fixtures."""

import hashlib
import json
import math
import xml.etree.ElementTree as ET
import runpy
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

TOOLS = Path(__file__).resolve().parent
SNAPSHOT = runpy.run_path(str(TOOLS / "source-snapshot.py"))
VERIFY = runpy.run_path(str(TOOLS / "verify-release.py"))
STEM = SNAPSHOT["STEM"]


class SnapshotTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.out = self.root / "dist"
        self.out.mkdir()
        self.profiles = [self.root / "full", self.root / "lite"]
        (self.root / "Cargo.lock").write_bytes(b"fixture")
        for p in self.profiles:
            p.mkdir()
            binary = self.out / (
                STEM + "-linux-x64" + ("-lite" if p.name == "lite" else "")
            )
            binary.write_bytes(p.name.encode())
            for name in SNAPSHOT["PROFILE_FILES"]:
                (p / name).write_bytes(name.encode())
            observed = hashlib.sha256(binary.read_bytes()).hexdigest()
            images = {"current": {"sha256": observed}}
            trained = {
                "edition": p.name,
                "sha256": {"ordered": observed, "published": observed},
            }
            (p / "images.json").write_text(json.dumps(images))
            (p / "training.json").write_text(json.dumps(trained))

    def snapshot(self):
        fn = SNAPSHOT["build"]
        with patch.dict(
            fn.__globals__,
            command=lambda *_: "fixture",
            sources=lambda: {"Cargo.lock": self.root / "Cargo.lock"},
        ):
            fn(self.out, self.profiles, [])

    def test_unreviewed_measurements_never_enter_public_snapshot(self):
        fn = SNAPSHOT["sources"]
        with patch.dict(fn.__globals__, command=lambda *args: "?? docs/measurements/private"):
            with self.assertRaisesRegex(ValueError, "Unreviewed"):
                fn()

    def test_crane_and_compact_marks(self):
        def paths(name):
            tree = ET.parse(TOOLS.parent / "assets/brand" / f"strelitzia{name}.svg")
            return [p.attrib["d"] for p in tree.iter("{http://www.w3.org/2000/svg}path")]

        full = paths("")
        silhouette = "".join(full[i] for i in (0, 1, 3, 4))
        for name in ("-papercut", "-papercut-white", "-symbolic"):
            self.assertEqual(paths(name), [silhouette])
        compact = paths("-b3-dark")
        for name in ("light", "ink", "ivory", "symbolic", "wordmark-dark", "wordmark-light"):
            self.assertEqual(paths("-b3-" + name), compact)
        # The segment from the crown to the tip is the upper edge of the beak.
        for body, crown in ((full[1], 4), (compact[1], 1), (paths("-small")[1], 4)):
            points = body.removeprefix("M").removesuffix("Z").split("L")
            x, y = map(float, points[crown].split())
            u, v = map(float, points[crown + 1].split())
            self.assertAlmostEqual(math.degrees(math.atan2(y - v, u - x)), 13, delta=0.01)

    def test_profile_records_in_both_archives(self):
        self.snapshot()
        meta = json.loads((self.out / (STEM + "-manifest.json")).read_bytes())
        checks = VERIFY["load_checksums"](self.out, STEM)
        with tarfile.open(self.out / (STEM + "-startup.tar.gz")) as bundle:
            for p in self.profiles:
                key = f"profiles/{p.name}/training.json"
                self.assertIn(key, meta["profiles"])
                self.assertEqual(
                    bundle.extractfile(f"{STEM}/{key}").read(),
                    (p / "training.json").read_bytes(),
                )
        for name, value in checks.items():
            self.assertEqual(VERIFY["file_record"](self.out / name)["sha256"], value)
        with self.assertRaises(FileExistsError):
            self.snapshot()

    def test_runner_bundle_keeps_exact_recipe_bytes(self):
        recipe = self.root / "fixture.vmod"
        recipe.write_bytes(b'{"tools":["tool"]}\n')
        license_file = self.root / "LICENSE"
        license_file.write_text("License text")
        sources = {"crates/violet-modules/runners/fixture.vmod": recipe,
                   "LICENSE": license_file, "other.vmod": recipe}
        SNAPSHOT["runner_bundle"](self.out, sources)
        with zipfile.ZipFile(self.out / (STEM + "-runners.zip")) as bundle:
            self.assertEqual(set(bundle.namelist()), {"runners/fixture.vmod", "runners/LICENSE.txt"})
            self.assertEqual(bundle.read("runners/fixture.vmod"), recipe.read_bytes())
            self.assertEqual(bundle.read("runners/LICENSE.txt"), license_file.read_bytes())

    def test_reject_stale_full_and_swapped_profiles(self):
        binary = self.out / (STEM + "-linux-x64")
        binary.write_bytes(b"unexpected")
        with self.assertRaisesRegex(ValueError, "Wrong training metadata"):
            self.snapshot()
        binary.write_bytes(b"full")
        self.profiles.reverse()
        with self.assertRaisesRegex(ValueError, "Stale"):
            self.snapshot()

    def test_link_measured_editions_sources_and_verified_sessions(self):
        name = STEM + "-linux-x64"
        full, lite = ({"sha256": k} for k in ["A", "B"])
        sums = {"sha256": "C"}
        packages = {name: full, name + "-lite": lite}
        files = {**packages, name + "-SHA256SUMS.txt": sums}
        source = {
            k: full
            for k in [
                "Cargo.toml",
                "Cargo.lock",
                "tools/verify",
                "tools/gpui.patch",
                "modules/foo.rs",
            ]
        }
        runs = [
            {
                "tabs": n,
                "verified_files": n,
                "passed": True,
                "edit_seconds": sec,
                "cycles": 1,
                "restored": 3,
            }
            for n, sec in [(50, 15), (100, 7200)]
        ]
        report = {
            "version": SNAPSHOT["VERSION"],
            "images": {"current": full},
            "qa": {
                "images": {"full": full, "lite": lite},
                "linux_delivery": {"manifest": sums, "packages": packages},
                "source_check": {"inputs": source},
            },
            "controls": {
                "lite-confirmation": {"images": {"baseline": full, "current": lite}}
            },
            "long_sessions": {"release": {"sha256": "A", "runs": runs}},
            "runs": [],
            "acceptance": {"met": 6},
        }
        verify = VERIFY["verify_workstation"]
        with patch.object(
            runpy,
            "run_path",
            return_value={
                "evaluate": lambda _: {"met": 6},
                "verify_samples": lambda _: None,
                "verify_order": lambda _: None,
            },
        ):
            verify(report, source, files)
            with self.assertRaisesRegex(ValueError, "editions"):
                verify(report, source, {**files, name + "-lite": full})
            with self.assertRaisesRegex(ValueError, "build inputs"):
                verify(report, {**source, "crates/app.rs": lite}, files)
            runs[1]["edit_seconds"] = 7199
            with self.assertRaisesRegex(ValueError, "session"):
                verify(report, source, files)
            report["acceptance"]["met"] = 7
            with self.assertRaisesRegex(ValueError, "scorecard"):
                verify(report, source, files)

    def test_windows_probe_statistics_belong_to_these_executables(self):
        from windows import startup

        csv_data = runpy.run_path(str(TOOLS / "test-windows-startup.py"))["csv_data"]
        path = "tools/windows/startup.py"
        raw = csv_data(2, stages=True, runtime="wine").replace("\r\n", "\n").encode()
        report = json.loads(json.dumps(startup.summarize(startup.decode(raw), 2, True)))
        report.update(launched=None, csv_sha256=hashlib.sha256(raw).hexdigest())
        runs = {}
        proof = {
            "probe": "probe",
            "editions": {},
            "probe_reporting": {"runs": runs, "collector_sha256": "collector"},
        }
        for title in ("Full", "Lite"):
            proof["editions"][title] = {"exe": title}
            runs[title] = {
                "exit": 0,
                "executed": {"edition": title, "program": title, "probe": "probe"},
                "imported": report,
            }
        check = VERIFY["verify_windows_observations"]
        source = {path: {"sha256": "collector"}}
        check(proof, source)
        for container, key, bad in [
            (runs["Full"]["executed"], "program", "Lite"),
            (runs["Lite"], "exit", 1),
            (report, "runtime", "windows"),
            (report["tasks"]["markdown"], "editable_at_most_70ms", 99),
            (report["samples"][-1], "dpi", 192),
        ]:
            with patch.dict(container, {key: bad}), self.assertRaises(ValueError):
                check(proof, source)

    def test_reproduction_checks_every_program_and_module(self):
        files = {key: {"sha256": key} for key in ["full", "lite", "ssh", "trajectory"]}
        proof = {
            "platform": "linux",
            "layout_sha256": "id",
            "matched": 4,
            "files": files,
        }
        expected = {"sha256": "id"}
        check = VERIFY["verify_reproduction"]
        check(proof, expected, "linux", files)
        for change in [
            {"platform": "windows"},
            {"layout_sha256": "another"},
            {"matched": 3},
            {"files": {**files, "lite": files["full"]}},
        ]:
            with self.assertRaisesRegex(ValueError, "reproduction"):
                check({**proof, **change}, expected, "linux", files)

    def test_reject_duplicate_and_parent_names(self):
        path = self.out / (STEM + "-SHA256SUMS.txt")
        for text in ["../escape", "other.bin", STEM + "-../sibling", STEM + "-ok"]:
            path.write_text(("a" * 64 + "  " + text + "\n") * 2)
            with self.assertRaises(ValueError):
                VERIFY["load_checksums"](self.out, STEM)


if __name__ == "__main__":
    unittest.main()
