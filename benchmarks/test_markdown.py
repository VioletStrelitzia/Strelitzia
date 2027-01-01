"""Offline harness invariants. No desktop, network, private corpus or compiler needed."""

import json
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
from lab import md_report as report
from lab import md_samples as samples
from lab import md_trials as trials
from lab.md_corpus import edits


class MarkdownEvidence(unittest.TestCase):
    def setUp(self):
        self.record = json.loads(report.ARCHIVED.read_bytes())

    def test_reviewed_report_round_trips_events_and_all_interactive_data(self):
        self.assertTrue(report.verify(self.record))
        html = report.html(self.record)
        raw = html.split('id="data">', 1)[1].split("</script>", 1)[0]
        self.assertEqual(json.loads(raw), self.record)
        self.assertEqual(html, (ROOT / "docs/performance/markdown-engine.html").read_text("utf-8"))
        hostile = {"value": "</script> 甲,\n\\\\," * 60}
        encoded = report.script_data(hostile)
        self.assertNotIn("</script>", encoded)
        self.assertEqual(json.loads(encoded), hostile)

    def test_prevent_mixed_inputs_and_stale_measurements(self):
        self.record["cost"]["source_sha256"] = "wrong"
        with self.assertRaisesRegex(ValueError, "different kernel"):
            report.verify(self.record)
        self.record["cost"]["source_sha256"] = self.record["source_sha256"]
        self.record["summary"]["native"]["input_ms"]["median"] = 0
        with self.assertRaisesRegex(ValueError, "Stale"):
            report.verify(self.record)

    def test_private_sample_metadata_cannot_stow_away(self):
        self.record["local"]["path"] = "not-allowed"
        with self.assertRaisesRegex(ValueError, "private sample"):
            report.verify(self.record)

    def test_small_observations_never_create_percentiles(self):
        self.assertNotIn("p95", report.stats([9, 11, 14]))
        self.assertEqual(report.stats(list(range(1, 121)))["p95"], 114)
        with self.assertRaises(ValueError):
            report.stats([float("nan")])

    def test_no_trial_extraction_without_matching_archive_and_inventory(self):
        with tempfile.TemporaryDirectory() as d:
            base = Path(d)
            f = base / "trial.zip"
            with zipfile.ZipFile(f, "w") as archive:
                archive.writestr("unexpected.txt", "unexpected")
            with self.assertRaisesRegex(ValueError, "digest"):
                trials.import_windows(f, "0" * 64, base)
            with patch.object(trials, "sources", return_value="x"):
                with self.assertRaisesRegex(ValueError, "paths"):
                    trials.import_windows(f, trials.digest(f), base)
            self.assertEqual(list(base.iterdir()), [f])

    def test_sample_uses_copies_under_both_caps(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            for i in range(80):
                (root / f"private{i}.md").write_bytes("笔记🌿\r\n".encode())
            (root / "omitted.log").write_text("ignore")
            source = samples.PrivateCopies(root)
            rows = list(source)
            self.assertEqual(len(rows), 64)
            self.assertLessEqual(source.bytes, 32 << 20)
            self.assertNotIn("private", json.dumps(rows))
            for _, case in rows:
                text = case["text"].encode()
                for batch in case["edits"]:
                    for a, b, value in reversed(batch):
                        text = text[:a] + value.encode() + text[b:]
                        text.decode()
                self.assertEqual(text, case["text"].encode())
            source.verify()
            self.assertEqual(source.checked, 64)
            next(iter(source.before)).write_bytes(b"changed")
            with self.assertRaisesRegex(RuntimeError, "changed"):
                source.verify()

    def test_reduction_and_multibyte_histories_are_reproducible(self):
        self.assertEqual(samples.minimize("一\nabc\nxyz", lambda s: "bc" in s), "bc")
        a = edits(101, 128)
        self.assertEqual(a, edits(101, 128))
        s = a["text"].encode()
        for group in a["edits"]:
            for left, right, insert in reversed(group):
                self.assertLessEqual(left, right)
                self.assertLessEqual(right, len(s))
                s = s[:left] + insert.encode() + s[right:]
                s.decode()


if __name__ == "__main__":
    unittest.main()
