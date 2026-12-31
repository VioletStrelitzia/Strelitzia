"""Sanity checks for simulation, stale inputs and the short-probe decision boundary."""

import sys
import unittest

import replay

sys.path.insert(0, str(replay.ROOT / "tools"))
from lab import build, desktop


class WorkTests(unittest.TestCase):
    def test_bytes_never_exceed_budget_even_after_resize(self):
        data = [
            [1, 1, 2, 3, 1],
            [2, 1, 2, 4, 1],
            [1, 1, 2, 3, 1],
            [1, 1, 6, 4, 0],
            [1, 1, 6, 4, 1],
            [1, 2, 16, 15, 1],
        ]
        for policy in replay.POLICIES:
            row = replay.simulate(replay.parse(data), policy, 7)
            self.assertLessEqual(row["peak_bytes"], 7)
            self.assertEqual(row["requests"], 6)
            self.assertEqual(row["hits"], 2)
            self.assertEqual(row["modeled_wait_us"], 22)
            self.assertEqual(row["saved_visible_us"], 7)
        self.assertRaises(ValueError, replay.simulate, [], "unknown", 5)

    def test_trace_never_keeps_file_names_or_extra_columns(self):
        for bad in [
            [],
            [["notes", 1, 2, 3, 1]],
            [[1, 2, 3, 4, 5]],
            [[1, 2, 3, 4, 0, "title"]],
            [[True, 2, 3, 4, 1]],
        ]:
            self.assertRaises(ValueError, replay.parse, bad)
        tr = "log work_pdf_decode=3 page-access owner=1 page=9 bytes=400 cost=52 visible=0 filename=secret"
        self.assertEqual(desktop.accesses(tr), [[1, 9, 400, 52, 0]])
        self.assertEqual(desktop.work_counts(tr), {"pdf_decode": 3})

    def test_frozen_statistics_and_short_pairs(self):
        r = replay.replay_history()
        self.assertEqual((r["met"], r["goals"]), (3, 14))
        self.assertEqual((r["opposite"], r["blocks"]), (11, 25))
        self.assertEqual(r["interval_ms"], [-17.5, 16])

        def pair(delta):
            return {"baseline": 60, "current": 60 + delta}

        self.assertEqual(desktop.assess([pair(30), pair(20)]), "inconclusive")
        self.assertEqual(desktop.assess([pair(20)] * 4), "possible slowdown")
        self.assertEqual(desktop.assess([pair(-3), pair(2)]), "no large signal")
        self.assertEqual(desktop.assess([pair(-30), pair(30)] * 3), "inconclusive")

    def test_mixed_input_selection(self):
        self.assertEqual(build.affected(["README.md", "docs/research/index.md"]), {"docs"})
        for path, area in [
            ("crates/violet-reader/src/text.rs", "reader"),
            ("docs/example/Spiral/Spiral-study.pdf", "reader"),
            ("crates/violet-core/src/history.rs", "edit"),
            ("crates/violet-app/src/jobs/pause.rs", "search"),
        ]:
            self.assertIn(area, build.affected([path]))
        self.assertEqual(build.affected(["Cargo.lock"]), {"app"})


if __name__ == "__main__":
    unittest.main()
