import unittest

from cache_budget import summarize


def report(budget):
    return {
        "sha256": "a",
        "seconds": 1,
        "platform": "test",
        "runs": [
            {
                "adapter": "gpu",
                "passed": True,
                "edit_seconds": 1.1,
                "tabs": 100,
                "cycles": 1,
                "restored": 3,
                "edits": 2,
                "verified_files": 100,
                "pressure": {
                    "budget_mib": budget,
                    "multiplier": 3,
                    "undo_verified": True,
                    "samples": [
                        {"first_us": 10 + i, "last_observed_us": 150, "callbacks": 2}
                        for i in range(100)
                    ],
                },
                "samples": [
                    {
                        "label": label,
                        "pss": 65536,
                        "swap": 0,
                        "evictions": 3,
                        "ledger": {
                            "loaded": 0 if label == "closed" else 100,
                            "text": 0 if label == "closed" else 10000,
                            "derived": 0 if label == "closed" else 20000,
                        },
                    }
                    for label in ("opened", "visited", "revisited", "end", "closed")
                ],
            }
        ],
    }


class CacheBudgetTests(unittest.TestCase):
    def setUp(self):
        self.series = [report(i) for i in (32, 128, 128, 32)]

    def test_two_revisits_retain_rare_latency_and_corresponding_pss(self):
        visit = self.series[0]["runs"][0]["pressure"]["samples"][0]
        visit.update(first_us=300000, last_observed_us=315000)
        result = summarize(self.series, "a")
        self.assertEqual(result["32"]["first_ms"]["max"], 300)
        self.assertEqual(result["32"]["revisited_pss_mib"], [64, 64])
        self.assertEqual(result["128"]["first_ms"]["n"], 200)

    def test_require_verified_undo_and_bytes(self):
        run = self.series[1]["runs"][0]
        run["pressure"]["undo_verified"] = False
        with self.assertRaises(ValueError):
            summarize(self.series, "a")
        run["pressure"]["undo_verified"] = True
        run["verified_files"] = 99
        with self.assertRaises(ValueError):
            summarize(self.series, "a")

    def test_reject_same_order_or_confounded_input(self):
        bad = [report(i) for i in (32, 128, 32, 128)]
        with self.assertRaises(ValueError):
            summarize(bad, "a")
        self.series[1]["runs"][0]["adapter"] = "other"
        with self.assertRaises(ValueError):
            summarize(self.series, "a")

    def test_reject_missing_callbacks(self):
        self.series[-1]["runs"][0]["pressure"]["samples"].pop()
        with self.assertRaises(ValueError):
            summarize(self.series, "a")


if __name__ == "__main__":
    unittest.main()
