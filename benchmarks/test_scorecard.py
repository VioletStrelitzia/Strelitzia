"""Validate the release scorecard using entirely synthetic timings."""

import unittest

from acceptance import GOALS, evaluate, startups, verify_order
from scorecard import stats, summarize, verify_samples


def startup(cold):
    rows = []
    for i in range(51):
        for task in ["Empty", "Gradient descent.md", "TenMiB.txt"]:
            for build in ["current", "baseline"] if i % 2 else ["baseline", "current"]:
                row = {
                    "build": build,
                    "round": i,
                    "task": task,
                    "pss": 18 * 1024,
                    "paint_ms": 850 if i == 0 else 30,
                    "editable_ms": 50,
                }
                if cold:
                    row["executable_pages_before"] = 0
                rows.append(row)
    return {"work": "results.json", "samples": rows}


class TestScorecard(unittest.TestCase):
    def test_warmup_not_counted_and_missed_joint_goal(self):
        cold, warm = startup(True), startup(False)
        cold["samples"][-6]["pss"] = 26 * 1024
        result = startups([cold, warm])
        self.assertEqual(result["warm"]["baseline"]["empty_joint_goal"]["total"], 50)
        self.assertEqual(result["warm"]["baseline"]["empty_joint_goal"]["met"], 50)
        self.assertEqual(
            result["cold"]["baseline"]["empty_25_mib_and_60_ms"]["met"], 49
        )
        self.assertEqual(result["cold"]["current"]["empty_25_mib_and_60_ms"]["met"], 50)

    def test_missing_reordered_and_warm_copies_rejected(self):
        cold, warm = startup(True), startup(False)
        rows = cold["samples"]
        rows[-2], rows[-1] = rows[-1], rows[-2]
        with self.assertRaises(ValueError):
            startups([cold, warm])
        rows.pop()
        with self.assertRaises(ValueError):
            startups([cold, warm])
        cold = startup(True)
        cold["samples"][22]["executable_pages_before"] = 1
        with self.assertRaises(ValueError):
            startups([cold, warm])

    def test_affinity_and_variant_passes_never_enter_the_scorecard(self):
        for row in [
            {"cpu_control": "unrestricted"},
            {"cpu_control": 0},
            {"prepared": {}},
            {"variant": "uncached"},
        ]:
            with (
                self.subTest(row=row),
                self.assertRaisesRegex(ValueError, "diagnostic"),
            ):
                evaluate({"runs": [{"work": "continuous.json", "samples": [row]}]})

    def test_recovery_placement_excluded_from_acceptance(self):
        run = {"work": "viewport.json", "samples": [{"state_diagnostic": {}}]}
        with self.assertRaisesRegex(ValueError, "scroll diagnostic"):
            evaluate({"runs": [run]})

    def test_tab_timing_does_not_enter_acceptance(self):
        run = {"work": "md-tabs.json", "samples": [{"tab_stages": []}]}
        with self.assertRaisesRegex(ValueError, "tab diagnostic"):
            evaluate({"runs": [run]})

    def test_tab_diagnostic_is_bound_to_one_measured_switch(self):
        sample = {
            "unit": "us",
            "clock": "wall",
            "columns": [
                "send_to_client",
                "dispatch_and_frame_before_viewport",
                "viewport",
                "trace_to_receiver",
            ],
            "entries": [[300, 1400, 250, 71]],
            "latency_us": 2020.7,
            "frame_us": [],
        }
        row = {
            "build": "current",
            "timedTab": True,
            "visits": [2.02],
            "returned": {"pss": 1000},
            "paragraphs": 10,
            "count": 1,
            "tab_stages": [sample],
            "tab_hold_ms": 50,
        }
        payload = [("run", "md-tabs.json", ["current"], [row])]
        report = summarize(payload, {"current": {}})
        value = report["summary"]["tab_diagnostic/50ms/viewport_ms"]["current"]
        self.assertEqual(value["median"], 0.25)
        verify_samples(report)
        sample["entries"][0][0] += 5
        with self.assertRaisesRegex(ValueError, "Tab timing"):
            verify_samples(report)

    def test_replay_compact_runs_and_reject_missing_slow_values(self):
        rows = [
            {
                "build": "current",
                "round": i,
                "task": "Empty",
                "pss": 15000,
                "swap": 0,
                "pss_kib": {"libvulkan_intel.so": 2000},
                "paint_ms": v,
            }
            for i, v in enumerate([700, 24, 26, 97])
        ]
        report = summarize(
            [("sample", "results.json", ["current"], rows)], {"current": {}}
        )
        verify_samples(report)
        samples = report["runs"][0]["samples"]
        self.assertNotIn("pss_kib", samples[-1])
        self.assertEqual(samples[-1]["intel_driver_kib"], 2000)
        self.assertEqual(report["summary"]["warm/Empty/ready_ms"]["current"]["max"], 97)
        last = samples.pop()
        with self.assertRaisesRegex(ValueError, "statistics"):
            verify_samples(report)
        samples.append(last)
        report["runs"].append(report["runs"][0])
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            verify_samples(report)

    def test_missing_callback_remains_a_censored_measurement(self):
        phase = {
            "keys": 3,
            "period_ms": 40,
            "exact": True,
            "to_viewport_us": [500, None, 2000],
            "paint_us": [100, None, 1200],
        }
        report = summarize(
            [
                (
                    "sample",
                    "continuous.json",
                    ["current"],
                    [{"name": "source.md", "build": "current", "phases": [phase]}],
                )
            ],
            {"current": {}},
        )
        verify_samples(report)
        group = report["summary"]["keyboard/source.md/latency_ms"]["current"]
        self.assertEqual((group["n"], group["max"], group["at_most_goal"]), (3, 40, 2))
        phase["exact"] = False
        with self.assertRaisesRegex(ValueError, "sequence"):
            verify_samples(report)

    def test_compact_driver_measurements_round_trip_without_modifying_input(self):
        sample = {
            "build": "current",
            "task": "Empty",
            "round": 1,
            "paint_ms": 40,
            "pss": 20500,
            "swap": 0,
            "pss_kib": {"libvulkan_intel.so": 2400},
            "footprints": [
                {
                    "target_ms": t,
                    "pss": 20500,
                    "anon": 8800,
                    "pss_kib": {"libvulkan_intel.so": 3072},
                }
                for t in (600, 5000, 30000)
            ],
        }
        raw = [("stage", "results.json", ["current"], [sample])]
        a = summarize(raw, {"current": {}})
        self.assertEqual(summarize(raw, {"current": {}}), a)
        verify_samples(a)
        self.assertIn("pss_kib", sample["footprints"][0])
        for t in (600, 5000, 30000):
            values = a["summary"][f"warm-stages/Empty/intel_driver_kib_{t}ms_mib"][
                "current"
            ]
            self.assertEqual(values["median"], 3)

    def test_interactive_controls_have_both_orders(self):
        runs = []
        for pair in (("baseline", "current"), ("current", "baseline")):
            notes = [
                {"name": name, "build": build}
                for name in ("source.md", "source.rs", "inline.md", "links.md")
                for build in pair
            ]
            runs.append({"work": "continuous.json", "samples": notes})
            runs.append(
                {
                    "work": "md-tabs.json",
                    "samples": [
                        {
                            "build": k,
                            "round": 0,
                            "varied": True,
                            "paragraphs": 6000,
                            "count": 10,
                        }
                        for k in pair
                    ],
                }
            )
            runs.append(
                {"work": "viewport.json", "samples": [{"build": k} for k in pair]}
            )
        verify_order(runs)
        runs[-1]["samples"].reverse()
        with self.assertRaisesRegex(ValueError, "opposite launch order for table"):
            verify_order(runs)
        runs[-1]["samples"].pop()
        with self.assertRaisesRegex(ValueError, "Invalid interactive pair"):
            verify_order(runs)

    def test_tail_goals_are_not_medians(self):
        groups = {
            label: {
                k: stats([1] * 98 + [20, 90], goal) for k in ["baseline", "current"]
            }
            for label, _, goal, _ in GOALS
        }
        report = evaluate({"summary": groups, "runs": [startup(False), startup(True)]})
        self.assertEqual(report["total"], 14)
        self.assertEqual(report["met"], 12)
        typing = report["targets"]["keyboard/source.md/latency_ms"]
        self.assertFalse(typing["met"])
        self.assertEqual(typing["current"], 20)
        self.assertTrue(report["targets"]["warm/Empty/ready_ms"]["met"])


if __name__ == "__main__":
    unittest.main()
