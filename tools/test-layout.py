"""Exercise release layout mapping with tiny, private fixtures and no compiler."""

import copy
import json
import tempfile
import unittest
from pathlib import Path

from build_layout import arrange, describe, local, tree_hash


class LayoutTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        directory = Path(tmp.name).resolve()
        self.old = directory / "first"
        self.new = directory / "replay 第二次"
        old_config = self.prepare(self.old, "original")
        self.config = self.prepare(self.new, "generated")
        self.target = self.new / "work"
        self.spec = describe(self.old, self.old / "work", old_config)
        self.canonical = self.new / "target/original/demo"

    @staticmethod
    def prepare(root, key):
        path = root / "target" / key / "demo"
        path.mkdir(parents=True)
        (path / "Cargo.toml").write_text('[package]\nname="demo"\n', encoding="utf-8")
        (path / "lib.rs").write_bytes(b"pub fn foo() {}")
        (root / "Cargo.lock").write_text("input")
        lock = path.parent / "Cargo.lock"
        lock.write_text("generated")
        config = path.parent / "config.toml"
        config.write_text(
            "[resolver]\nlockfile-path = "
            + json.dumps(str(lock))
            + "\n[patch.crates-io]\ndemo.path = "
            + json.dumps(str(path))
            + "\n",
            encoding="utf-8",
        )
        return config

    def test_fresh_path_replay_without_original_sources(self):
        original = self.new / "target/generated/demo/lib.rs"
        # Deliberately make the old input unavailable.
        (self.old / "target/original/demo/lib.rs").unlink()
        arrange(self.new, self.target, self.config, self.spec)
        self.assertEqual(describe(self.new, self.target, self.config), self.spec)
        self.assertTrue(original.samefile(self.canonical / "lib.rs"))
        self.assertNotIn(str(self.old), self.config.read_text())
        self.assertNotIn(str(self.old), json.dumps(self.spec))

    def test_changed_input_and_changed_lock_rejected(self):
        (self.new / "target/generated/demo/lib.rs").write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "Regenerated"):
            arrange(self.new, self.target, self.config, self.spec)
        self.assertFalse(self.canonical.exists())
        (self.new / "Cargo.lock").write_bytes(b"new")
        with self.assertRaisesRegex(ValueError, "Cargo inputs"):
            arrange(self.new, self.target, self.config, self.spec)

    def test_never_overwrite_or_escape(self):
        for invalid in [
            "../demo",
            "a/../b/demo",
            str(self.old / "target/original/demo"),
        ]:
            broken = copy.deepcopy(self.spec)
            broken["patches"]["demo"]["path"] = invalid
            with self.assertRaises(ValueError):
                arrange(self.new, self.target, self.config, broken)
        self.canonical.mkdir(parents=True)
        with self.assertRaises(FileExistsError):
            arrange(self.new, self.target, self.config, self.spec)
        self.assertEqual(list(self.canonical.iterdir()), [])

    def test_symlinks_are_outside_the_layout_contract(self):
        path = self.new / "target/generated/demo"
        (path / "link").symlink_to(self.old / "Cargo.lock")
        with self.assertRaises(ValueError):
            tree_hash(path)
        with self.assertRaises(ValueError):
            local(self.new, path / "link")


if __name__ == "__main__":
    unittest.main()
