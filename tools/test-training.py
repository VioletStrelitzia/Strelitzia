"""Small regression checks for the optional native Linux layout pass."""

import json
import tempfile
import unittest
from pathlib import Path

from native_order import WORKLOADS, augment, covered


class LayoutTest(unittest.TestCase):
    def test_repeated_observations_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            image = {"bytes": 32768, "sha256": "fixture"}
            (root / "images.json").write_text(json.dumps({"current": image}))
            snapshots = {w: [[0, 4096, 8192, 16384], [0, 8192, 12288, 16384]] for w in WORKLOADS}
            (root / "native-pages.json").write_text(json.dumps(snapshots))
            result = covered(root, image, 4096, 16384)
            self.assertEqual(result, {w: {8192} for w in WORKLOADS})
            with self.assertRaisesRegex(ValueError, "another build"):
                covered(root, dict(image, sha256="stale"), 4096, 16384)
            snapshots[WORKLOADS[0]][1] = []
            (root / "native-pages.json").write_text(json.dumps(snapshots))
            with self.assertRaisesRegex(ValueError, "Missing"):
                covered(root, image, 4096, 16384)

    def test_original_order_ambiguous_names_and_boundary(self):
        symbols = [
            ("_Rprefix", 0, 100),
            ("_Rnear", 8160, 64),
            ("_Roverload", 8192, 200),
            ("_Roverload", 9192, 200),
            ("_Rlarge", 10300, 70000),
            ("not_rust", 9800, 8),
            ("_Rdoc", 9300, 400),
            ("_Rnever", 16384, 256),
            ("_Rtext", 20480, 256),
        ]
        order = ["_start", "main", "_Rwarm", "_Rdoc"]
        hits = dict(zip(WORKLOADS, [{"_Rwarm"}, {"_Rdoc"}, {"_Rwarm"}], strict=True))
        pages = dict(zip(WORKLOADS, [{0, 8192}, {8192}, {20480}], strict=True))
        self.assertEqual(
            augment(symbols, order, hits, pages, 4096),
            ["_start", "main", "_Rwarm", "_Rnear", "_Rdoc", "_Rtext"],
        )
        with self.assertRaisesRegex(ValueError, "order"):
            augment(symbols, order, {k: set() for k in WORKLOADS}, pages, 4096)


if __name__ == "__main__":
    unittest.main()
