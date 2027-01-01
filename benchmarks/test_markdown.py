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
from lab import md_boundaries as boundaries
from lab import md_profile as profile
from lab import md_report as report
from lab import md_samples as samples
from lab import md_trials as trials
from lab import md_vault as vault
from lab.md_corpus import edits, nested_tables


class MarkdownEvidence(unittest.TestCase):
    def setUp(self):
        self.record = json.loads(report.ARCHIVED.read_bytes())

    def test_reviewed_report_round_trips_events_and_all_interactive_data(self):
        self.assertTrue(report.verify(self.record))
        html = report.html(self.record)
        raw = html.split('id="data">', 1)[1].split("</script>", 1)[0]
        self.assertEqual(json.loads(raw), self.record)
        self.assertEqual(
            html, (ROOT / "docs/performance/markdown-engine.html").read_text("utf-8")
        )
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

    def test_profile_requires_complete_inputs_and_retains_outliers(self):
        pairs = self.record["cost"]["pairs"]
        summary = profile.summarize(pairs)
        native = summary["native"]["mixed_document"]
        self.assertEqual(native["n"], 24)
        self.assertEqual(native["goal_ms"], 11)
        self.assertEqual(
            native["max"], self.record["summary"]["native"]["mixed_document_ms"]["max"]
        )
        self.assertNotIn("p95", native)
        with self.assertRaises(ValueError):
            profile.summarize(pairs[:1])
        pairs[-1]["reference"]["table"]["bytes"] += 1
        with self.assertRaises(ValueError):
            profile.summarize(pairs)

    def test_no_missing_or_out_of_order_profile_phase(self):
        rows = [{"scene": "table", "bytes": 100, "events": 6, "leaves": 1, "check": 12}]
        for k in ("flat", "rope", "document"):
            rows.append(
                {
                    "stage": k,
                    "build_drop_ns": [[11, 1]] * 6,
                    "allocations": 1,
                    "peak_bytes": 20,
                    "result_bytes": 10,
                }
            )

        def load():
            return profile.decode(
                b"\n".join(json.dumps(r).encode() for r in rows), "table"
            )

        self.assertEqual(load()["document"]["allocations"], 1)
        rows[1], rows[2] = rows[2], rows[1]
        with self.assertRaises(ValueError):
            load()
        rows[1], rows[2] = rows[2], rows[1]
        rows[3]["result_bytes"] = 32
        with self.assertRaises(ValueError):
            load()
        rows.pop()
        with self.assertRaises(ValueError):
            load()

    def test_frozen_signatures_cover_inputs_and_every_state(self):
        from lab.markdown import expectations, signature
        from lab.md_corpus import edits

        self.assertEqual(len(expectations()), 1619)
        row = {"syntax": "s", "nav": "n", "full": ["doc", "view"]}
        data = edits(1, 2)
        original = signature(data, [row, row, row])
        self.assertNotEqual(
            original, signature(data, [row, dict(row, syntax="broken"), row])
        )
        self.assertNotEqual(original, signature(edits(1, 3), [row, row, row]))

    def test_presentation_is_not_assigned_to_a_discarded_or_superseded_frame(self):
        from lab.frame_samples import stages

        log = """1970-01-01T00:00:00.000005Z edit handled handler_us=2
violet-frame key_up_draw us=9 ticket=0
violet-frame draw us=10 ticket=0
1970-01-01T00:00:00.000019Z editor response kind="input" delta_us=16
1970-01-01T00:00:00.000020Z viewport shaped=1 grids=0 paint_us=6 layout_us=4
violet-frame render us=30 ticket=0
violet-frame feedback us=31 ticket=7
violet-frame submit us=33 ticket=0
violet-frame present us=37 ticket=0
1970-01-01T00:00:00.000041Z Markdown timing owner=2 revision=1 queue_us=3 parse_us=5
violet-present discarded frame=7
violet-present timestamp=119000 refresh=16666666 frame=8
"""
        events = [{"wall": 1, "clock": 60, "stop": 50, "kind": "input"}]
        (row,) = stages(log, events)
        self.assertTrue(row["discarded"] and row["key_up_draw"])
        self.assertIsNone(row["feedback"])
        self.assertEqual(
            (row["wait"], row["layout"], row["swap"], row["before_queue"]),
            (5, 4, 4, 30),
        )
        confirmed = log.replace(
            "discarded frame=7", "timestamp=110000 refresh=16666666 frame=7"
        )
        self.assertEqual(stages(confirmed, events)[0]["feedback"], 50)
        with self.assertRaisesRegex(ValueError, "superseded"):
            stages(log.replace("render us=30", "draw us=30"), events)
        with self.assertRaisesRegex(ValueError, "coalesced"):
            stages(log + log, events)

    def test_extended_history_has_distinct_keys_and_closes_every_edit(self):
        from lab.text_cases import cases

        seen = set()
        edits = 0
        for name, data in cases():
            self.assertNotIn(name, seen)
            seen.add(name)
            original = state = data["text"].encode()
            for batch in data.get("edits", []):
                for a, b, replacement in reversed(batch):
                    state = state[:a] + replacement.encode() + state[b:]
                edits += 1
                state.decode()
            self.assertEqual(state, original)
        self.assertEqual((len(seen), edits), (1000, 512))

    def test_kernel_probe_rejects_missing_samples_and_output_changes(self):
        from lab.text_kernel import EXPECTED, SHEET, decode

        entries = [
            {
                "name": name,
                "unit": unit,
                "time_ns": [1] * 4,
                "bytes": 80,
                "check": [2, 3, 4],
                "allocations": 0,
                "peak": 0,
            }
            for name, unit in sorted(EXPECTED)
        ]
        page = next(x for x in entries if x["name"] == "xlsx")
        entries.remove(page)

        def load(digest=SHEET):
            return decode(
                "\n".join(map(json.dumps, [*entries, {"owned_in_multiline": 0}])),
                "\n".join(map(json.dumps, [{"sheet_blake3": digest}, page])),
            )

        self.assertEqual(len(load()), len(EXPECTED))
        with self.assertRaises(ValueError):
            load("different")
        next(v for v in entries if v["unit"] == "motion")["peak"] = 128
        with self.assertRaises(ValueError):
            load()

    def test_no_trial_extraction_without_matching_archive_and_inventory(self):
        with tempfile.TemporaryDirectory() as d:
            base = Path(d)
            f = base / "trial.zip"
            with zipfile.ZipFile(f, "w") as archive:
                archive.writestr("unexpected.txt", "unexpected")
            with self.assertRaisesRegex(ValueError, "digest"):
                trials.import_windows(f, "0" * 64, base)
            with (
                patch.object(trials, "sources", return_value="x"),
                self.assertRaisesRegex(ValueError, "paths"),
            ):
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

    def test_local_profile_accepts_only_aggregate_metrics(self):
        row = {
            "documents": 3,
            "bytes": 165,
            "max_parser_bytes": 74,
            "estimated_bytes": 816,
            "parser_ns": [4, 5, 8],
            "document_ns": [10, 14, 18],
        }
        profile.validate_batch(row, 3, 165)
        for change in (
            {"path": "not-public"},
            {"parser_ns": [12]},
            {"bytes": 164},
            {"max_parser_bytes": -1},
        ):
            with self.assertRaises(ValueError):
                profile.validate_batch({**row, **change}, 3, 165)

    def test_nested_table_corpus_has_distinct_cases(self):
        rows = list(nested_tables())
        self.assertEqual(len(rows), 432)
        self.assertEqual(len(dict(rows)), len(rows))
        self.assertEqual(len({v["text"] for _, v in rows}), len(rows))

    def test_boundary_edits_restore_every_sample_and_keep_notes_private(self):
        template = (
            "# 标题\r\n\r\n> 甲乙丙丁\r\n> 后文\r\n> \r\n> 测试正文\r\n> \r\n"
            "- 一级\r\n  - 二级\r\n- [x] 任务\r\n"
            "```text\r\nx\r\n```\r\n"
            "$$\r\nx+y\r\n$$\r\n\\[\r\nX\r\n\\]\r\n"
            "参见 [[引用]]，**问题？**例如\r\n第二行的说明文字\r\n"
            "| 甲 | 乙 |\r\n|---|---|\r\n|值|名|\r\n"
        ).encode()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for i in range(69):
                (root / f"secret-{i}.md").write_bytes(template * 10 + str(i).encode())
            (root / "largest.md").write_bytes(template * 60)
            (root / ".hidden.md").write_bytes(b"hidden")
            (root / "ignored.md").write_bytes(b"\xff")
            source = samples.PrivateCopies(root, focused=True)
            coverage = {}
            cases = list(boundaries.stress(source, coverage))
            self.assertTrue(boundaries.BOUNDARIES.keys() <= coverage.keys())
            self.assertIn("delete_fence", coverage)
            self.assertIn("delete_alignment", coverage)
            self.assertTrue(all(n <= 2 for n in coverage.values()))
            self.assertEqual(next(iter(source.before)).name, "largest.md")
            self.assertLessEqual(len(source.before), samples.MAX_FILES)
            self.assertNotIn(root / ".hidden.md", source.before)
            self.assertNotIn(root / "ignored.md", source.before)
            for _, case in cases:
                raw = case["text"].encode()
                for ((a, b, value),) in case["edits"]:
                    self.assertNotEqual(raw[a - 1 : a + 1], b"\r\n")
                    raw = raw[:a] + value.encode() + raw[b:]
                    raw.decode()
                self.assertEqual(raw, case["text"].encode())
            source.verify()
            self.assertEqual(len(cases), source.checked + sum(coverage.values()))
            desktop = samples.PrivateCopies(root, focused=True)
            raw, line, notes = vault.fixtures(desktop)
            desktop.verify()
            self.assertTrue(raw.splitlines()[line].startswith(b"> "))
            self.assertEqual(len({vault.signature(b) for b in notes}), 10)
            self.assertEqual(source.before, desktop.before)
            with self.assertRaisesRegex(ValueError, "ten distinct"):
                vault.fixtures(samples.PrivateCopies(self._only_one(root, template)))

    @staticmethod
    def _only_one(root, template):
        one = root / "one"
        one.mkdir()
        (one / "a.md").write_bytes(template * 10)
        return one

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
