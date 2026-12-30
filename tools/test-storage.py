"""Check the storage CLI against miniature disposable checkouts only."""

import fcntl
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

TOOLS = Path(__file__).resolve().parent


class StorageTest(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name).resolve()
        self.target = self.root / "target"
        self.release = self.target / "release"
        self.cache = self.release / "build"
        self.work = self.target / "bench-ABC123"
        for folder in (
            self.root / "tools",
            self.root / "crates/violet-app",
            self.cache,
            self.work,
        ):
            folder.mkdir(parents=True)
        for rel in (
            "crates/violet-app/Cargo.toml",
            "Cargo.lock",
            "target/release/.cargo-lock",
        ):
            (self.root / rel).touch()
        for script in ("storage.py", "archive-bench.py"):
            shutil.copyfile(TOOLS / script, self.root / "tools" / script)
        (self.work / "weston.log").write_text("fixture")
        (self.work / "results.json").write_text("[]")
        self.protected = self.release / "violet"
        self.protected.write_bytes(b"do not remove")
        self.object = self.cache / "app.o"
        self.object.write_bytes(b"o" * 10000)

    def invoke(self, *flags, archive=False, fail=False):
        file = self.root / "tools" / ("archive-bench.py" if archive else "storage.py")
        result = subprocess.run(
            [sys.executable, "-B", file, *flags],
            check=False,
            cwd=self.root,
            capture_output=True,
            text=True,
            timeout=30,
        )
        self.assertEqual(self.protected.read_bytes(), b"do not remove")
        if fail:
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertTrue(self.object.exists())
            return result.stderr
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_dry_run_and_hardlinks(self):
        (self.cache / "linked").hardlink_to(self.protected)
        (self.cache / "link").symlink_to(self.protected)
        (self.cache / "copy").hardlink_to(self.object)
        report = self.invoke()
        self.assertFalse(report["pruned"])
        self.assertEqual(
            report["hardlink_bytes_retained_elsewhere"],
            self.protected.stat().st_blocks * 512,
        )
        self.assertEqual(
            report["hardlink_bytes_with_all_links_selected"],
            self.object.stat().st_blocks * 512,
        )
        self.assertTrue(self.invoke("--prune-cargo")["pruned"])
        self.assertFalse(self.cache.exists())
        self.assertTrue((self.release / ".cargo-lock").exists())
        self.assertFalse(self.invoke("--prune-cargo")["pruned"])

    def test_overview_accounts_for_links_and_never_deletes(self):
        dist = self.root / "dist"
        dist.mkdir()
        image = dist / "violet"
        image.hardlink_to(self.protected)
        (self.cache / "shared").hardlink_to(image)
        (self.target / "qa").symlink_to(self.root, target_is_directory=True)
        record = self.invoke("--overview", "--max-gib", "1")
        self.assertTrue(record["within_budget"])
        self.assertEqual(record["duplicate_entries"], 2)
        self.assertEqual(record["unavailable_or_foreign_entries"], 0)
        self.assertEqual(
            record["by_group"]["dist"],
            (image.stat().st_blocks + dist.stat().st_blocks) * 512,
        )
        expected = int(subprocess.check_output(["du", "-sxB1", self.root]).split()[0])
        self.assertEqual(record["allocated_bytes"], expected)
        self.assertEqual(sum(record["by_group"].values()), expected)
        self.invoke("--overview", "--max-gib", "0.000001", fail=True)
        self.invoke("--max-gib", "1", "--prune-cargo", fail=True)
        self.invoke("--overview", "--prune-cargo", fail=True)
        self.assertTrue(self.object.is_file() and self.protected.samefile(image))

    def test_lock_and_live_handles(self):
        with (self.release / ".cargo-lock").open("r+b") as f:
            fcntl.flock(f, fcntl.LOCK_EX)
            self.assertIn("BlockingIOError", self.invoke("--prune-cargo", fail=True))
        with self.object.open("rb"):
            self.assertIn("in use", self.invoke("--prune-cargo", fail=True))

    def test_unexpected_content_or_redirect(self):
        draft = self.cache / "lost.draft"
        draft.write_bytes(b"unsaved")
        self.assertIn("persistent", self.invoke("--prune-cargo", fail=True))
        self.assertEqual(draft.read_bytes(), b"unsaved")
        (self.release / "deps").symlink_to(self.root)
        self.assertIn("Unexpected Cargo cache", self.invoke("--prune-cargo", fail=True))

    def age(self):
        for p in [*self.work.rglob("*"), self.work]:
            os.utime(p, (10, 10), follow_symlinks=False)

    def test_aged_private_caches_only(self):
        for n in [1, 2]:
            f = self.work / f"font-catalog-{n}/violet/font-catalog-v1"
            f.parent.mkdir(parents=True)
            f.write_bytes(b"cache")
        unknown = f.parent / "user"
        unknown.write_bytes(b"retained")
        self.assertEqual(self.invoke("--test-caches")["directories"], 0)
        self.age()
        self.assertEqual(self.invoke("--prune-test-caches")["directories"], 1)
        self.assertEqual(unknown.read_bytes(), b"retained")
        self.assertFalse((self.work / "font-catalog-1").exists())
        self.assertTrue((self.work / "results.json").exists())

    def desktop_case(self, name="ime-fixt01", paths=("mesa_shader_cache",)):
        directory = self.target / "qa" / name
        directory.mkdir(parents=True)
        for marker in ("committed.png", "cancelled.png", "report.json"):
            (directory / marker).write_bytes(b"test")
        for rel in paths:
            cache = directory / rel
            (cache / "fe").mkdir(parents=True)
            (cache / "index").write_bytes(b"index")
            (cache / "marker").touch()
            (cache / "fe" / ("b" * 62)).write_bytes(b"shader")
        return directory

    def age_cases(self):
        for p in (self.target / "qa").rglob("*"):
            os.utime(p, (10, 10), follow_symlinks=False)

    def test_desktop_caches_keep_results_and_active_runs(self):
        case = self.desktop_case()
        marker = case / "committed.png"
        draft = case / "violet/doc.draft"
        draft.parent.mkdir()
        draft.write_bytes(b"draft")
        stages = ("50/.cache/mesa_shader_cache", "100/.cache/mesa_shader_cache")
        soak = self.desktop_case("soak-xyz123", stages)
        self.assertEqual(self.invoke("--desktop-caches")["directories"], 0)
        self.age_cases()
        listing = self.invoke("--desktop-caches")
        self.assertEqual(listing["directories"], 3)
        self.assertFalse(listing["pruned"])
        self.assertEqual(self.invoke("--test-caches")["directories"], 0)
        with marker.open("rb"):
            self.assertIn("in use", self.invoke("--prune-desktop-caches", fail=True))
        self.assertTrue(all((soak / path).exists() for path in stages))
        result = self.invoke("--prune-desktop-caches")
        self.assertTrue(result["pruned"])
        self.assertEqual(result["paths"], listing["paths"])
        self.assertFalse((case / "mesa_shader_cache").exists())
        self.assertFalse(any((soak / path).exists() for path in stages))
        self.assertEqual(draft.read_bytes(), b"draft")
        self.assertEqual(marker.read_bytes(), b"test")
        self.assertTrue((soak / "report.json").exists())

    def test_desktop_caches_reject_ambiguous_or_redirected_paths(self):
        self.desktop_case("other-xyz123")
        case = self.desktop_case()
        (case / "mesa_shader_cache/foreign").touch()
        extra = self.desktop_case("ime-extras")
        (extra / "mesa_shader_cache/marker").write_bytes(b"unrelated")
        missing = self.desktop_case("ime-absent")
        (missing / "cancelled.png").unlink()
        symlink = self.desktop_case("ime-static")
        (symlink / "mesa_shader_cache/fe" / ("d" * 38)).symlink_to(self.protected)
        linked = self.desktop_case("ime-linked")
        (linked / "mesa_shader_cache/fe" / ("d" * 38)).hardlink_to(self.protected)
        soak = self.desktop_case("soak-failed")
        (soak / "50").mkdir()
        (soak / "50/.cache").symlink_to(soak, target_is_directory=True)
        self.age_cases()
        self.assertEqual(self.invoke("--prune-desktop-caches")["directories"], 0)
        self.assertTrue((soak / "mesa_shader_cache/index").is_file())
        self.assertTrue((case / "mesa_shader_cache/foreign").is_file())

    def test_verified_archive_and_small_unprofitable_input(self):
        member = self.work / "calls-1"
        header = b"# callgrind format\n"
        member.write_bytes(header)
        self.age()
        self.assertFalse(self.invoke("--apply", archive=True)["applied"])
        self.assertEqual(member.read_bytes(), header)
        self.assertEqual(list((self.target / "archives").glob("verified-*")), [])
        original = header + b"repeat\n" * 30000
        member.write_bytes(original)
        other = self.work / "TenMiB.txt"
        other.write_text("not the generated test input")
        order = self.work / "startup.order"
        order.write_text("keep")
        self.age()
        self.assertEqual(self.invoke(archive=True)["selected"], 1)
        self.assertTrue(member.exists())
        result = self.invoke("--apply", archive=True)
        self.assertTrue(result["applied"])
        self.assertFalse(member.exists())
        self.assertEqual(order.read_text(), "keep")
        self.assertTrue(other.exists())
        archive = self.root / result["archive"]
        self.assertEqual(
            hashlib.sha256(archive.read_bytes()).hexdigest(), result["sha256"]
        )
        restored = subprocess.check_output(
            ["tar", "--zstd", "-xOf", archive, "--", str(member.relative_to(self.root))]
        )
        self.assertEqual(restored, original)

    def test_archive_discovery_skips_links_and_keeps_scanning(self):
        raw = b"# callgrind format\n" + b"trace\n" * 40000
        held = self.work / "calls-0"
        held.write_bytes(raw)
        source = self.target / "held"
        source.hardlink_to(held)
        alias = self.work / "calls-1"
        alias.symlink_to(source)
        (self.work / "calls-2").mkdir()
        valid = self.work / "calls-3"
        valid.write_bytes(raw)
        self.age()
        self.assertEqual(self.invoke(archive=True)["selected"], 1)
        self.assertTrue(self.invoke("--apply", archive=True)["applied"])
        self.assertTrue(held.samefile(source) and alias.is_symlink())
        self.assertTrue((self.work / "calls-2").is_dir())
        self.assertEqual(held.read_bytes(), raw)
        self.assertFalse(valid.exists())

    def test_only_exact_notes_in_completed_runs(self):
        directory = self.target / "qa/tabs-aB31Xe"
        notes = directory / "notes"
        notes.mkdir(parents=True)
        text = (
            "# Note 0\n\n"
            + "正文 **粗体** 和 [链接](example.md) 与 `code`。\n\n" * 6000
        )
        sample = notes / "note-0.md"
        changed = notes / "note-1.md"
        sample.write_text(text)
        changed.write_text(text.replace("Note 0", "Note 1") + "edited")
        for p in (sample, changed):
            os.utime(p, (1, 1))
        self.assertFalse(self.invoke("--tab-notes", archive=True)["selected"])
        result = directory / "results.json"
        result.write_text('[{"round":0}]')
        self.assertFalse(self.invoke("--tab-notes", archive=True)["selected"])
        os.utime(result, (1, 1))
        self.assertEqual(self.invoke("--tab-notes", archive=True)["selected"], 1)
        entry = self.invoke("--tab-notes", "--apply", archive=True)
        self.assertTrue(entry["applied"])
        self.assertFalse(sample.exists())
        self.assertTrue(changed.read_text().endswith("edited"))
        self.assertTrue(result.is_file())
        restored = subprocess.check_output(
            [
                "tar",
                "--zstd",
                "-xOf",
                self.root / entry["archive"],
                "--",
                str(sample.relative_to(self.root)),
            ]
        )
        self.assertEqual(restored, text.encode())


if __name__ == "__main__":
    unittest.main()
