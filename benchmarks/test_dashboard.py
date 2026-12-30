"""Consistency checks for the offline performance report."""

import unittest

from dashboard import cache_comparison, scrolling, sessions, startup


class DashboardChecks(unittest.TestCase):
    def test_startup_counts_are_per_mode_and_exclude_round_zero(self):
        columns = (
            "empty_25_mib_and_60_ms",
            "Gradient descent.md_70_ms",
            "TenMiB.txt_70_ms",
        )
        pair = {"baseline": "full-hash", "current": "lite-hash"}
        goals = {
            key: {column: {"met": 1, "total": 2} for column in columns} for key in pair
        }
        rows = [
            {
                "round": i,
                "build": key,
                "paint_ms": 61 if i == 0 or (cold and key == "current") else 60,
                "pss": 25 * 1024,
                **({"executable_pages_before": 0} if cold else {}),
            }
            for i in (0, 1)
            for key in pair
            for cold in (True, False)
        ]
        control = {
            "runs": [{"samples": rows}],
            "images": pair,
            "combined_25MiB_60ms": {
                "warm": {"baseline": 1, "current": 1},
                "cold": {"baseline": 1, "current": 0},
            },
        }
        report = {
            "acceptance": {"combined_startup_rates": {"warm": goals, "cold": goals}},
            "qa": {"images": {"full": "full-hash", "lite": "lite-hash"}},
            "controls": {"lite-confirmation": control},
        }
        result = startup(report)
        self.assertEqual(result["warm"]["editions"], [[1, 1], [1, 1]])
        self.assertEqual(result["cold"]["editions"], [[1, 1], [0, 1]])
        control["combined_25MiB_60ms"]["cold"]["current"] = 1
        with self.assertRaises(ValueError):
            startup(report)

    def test_scrolling_keeps_all_frames_and_checks_the_background_writes(self):
        pair = {"baseline": "old", "current": "new"}
        controls = {}
        for mode in ("content", "inside", "later"):
            controls["scroll_state_" + mode] = {
                "images": pair,
                "runs": [
                    {
                        "samples": [
                            {
                                "build": build,
                                "frame_us": [1000, 8000],
                                "state_diagnostic": {
                                    "mode": mode,
                                    "writes_at_us": list(range(48)),
                                },
                            }
                            for _ in range(2)
                            for build in pair
                        ]
                    }
                ],
                "summary": {"scroll/table/frame_ms": {k: {"n": 4} for k in pair}},
            }
        report = {"images": pair, "controls": controls}
        self.assertEqual(scrolling(report)["content"]["current"]["n"], 4)
        item = controls["scroll_state_content"]["runs"][0]["samples"][0]
        item["state_diagnostic"]["writes_at_us"].pop()
        with self.assertRaises(ValueError):
            scrolling(report)

    def test_budget_order_and_edition_identity(self):
        entry = {"revisited_pss_mib": [115, 121], "first_ms": {}, "evictions": [10, 15]}
        report = {
            "images": {"current": {"sha256": "full"}},
            "cache_pressure": {
                "sha256": "full",
                "summary": {"128": entry, "32": entry},
            },
        }
        rows = cache_comparison(report)
        self.assertEqual([r["mib"] for r in rows], [32, 128])
        self.assertEqual([rows[0]["pss"], rows[0]["evictions"]], [118, 25])
        report["cache_pressure"]["sha256"] = "lite"
        with self.assertRaises(ValueError):
            cache_comparison(report)

    def test_sessions_require_a_matching_two_hour_release_run(self):
        trial = {
            "tabs": 100,
            "passed": True,
            "edit_seconds": 7199,
            "cycles": 24,
            "samples": [],
        }
        release = {"sha256": "A", "runs": [trial]}
        report = {
            "images": {"current": {"sha256": "A"}},
            "long_sessions": {"release": release},
        }
        with self.assertRaises(ValueError):
            sessions(report)
        trial["edit_seconds"] = 7200
        release["sha256"] = "B"
        with self.assertRaises(ValueError):
            sessions(report)


if __name__ == "__main__":
    unittest.main()
