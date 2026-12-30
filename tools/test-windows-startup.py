"""Probe CSV fixtures, including round zero, incomplete exits, and DPI stages."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from windows import startup as probe


def csv_data(rounds=2, *, stages=False, runtime="windows"):
    rows = [",".join(probe.COLUMNS)]
    for r in range(rounds + 1):
        for task in probe.TASKS:
            ready = 10_000_000 if r == 0 else 18_000 + r * 1000
            paint = ready if task == "empty" else ready - 1000
            for ms in probe.STAGES if r and stages else probe.STAGES[:1]:
                sample = ready + ms * 1000
                rows.append(
                    f"{runtime},{task},{r},2000,{paint},{ready},3000,120,{ms},"
                    f"{sample},1048576,3145728,4194304,19"
                )
    return "\r\n".join(rows) + "\r\n"


class ProbeReportTests(unittest.TestCase):
    def test_stage_counts_and_warmup(self):
        for encoding in ("utf-8", "utf-8-sig", "utf-16"):
            data = csv_data(50, stages=True).encode(encoding)
            table = probe.summarize(probe.decode(data), 50, True)
            self.assertEqual(len(table["samples"]), 453)
            self.assertEqual(table["dpi"], [120])
            self.assertIsNone(table["tasks"]["empty"]["editable_at_most_70ms"])
            doc = table["tasks"]["markdown"]
            self.assertEqual(doc["paint_at_most_60ms"], 43)
            self.assertEqual(doc["editable_at_most_70ms"], 50)
            self.assertEqual(
                doc["time_ms"]["ready"],
                {"n": 50, "median": 43.5, "p95": 66.0, "p99": 68.0, "max": 68.0},
            )
            end = doc["memory_after_ready"]["30000"]
            self.assertEqual(end["working_set_mib"]["median"], 1)
            self.assertEqual(end["private_mib"]["n"], 50)
            self.assertEqual(end["observed_after_ready_ms"]["max"], 30000)

    def test_missing_stages_or_rounds(self):
        data = probe.decode(csv_data(stages=True).encode())
        for samples in (data[:-1], data[3:], data[:6], data + data, data[::-1]):
            with self.assertRaises(ValueError):
                probe.summarize(samples, 2, True)
        with self.assertRaises(ValueError):
            probe.summarize(data, 2, False)
        with self.assertRaises(ValueError):
            probe.summarize(data, 3, True)
        data[4]["window_visible_us"] += 1
        with self.assertRaises(ValueError):
            probe.summarize(data, 2, True)

    def test_malformed_and_mixed_runtime(self):
        source = csv_data()
        for raw in (
            source[3:],
            source.replace(",120,", ",-1,"),
            source.replace(",120,", ",0,"),
            source.replace(",2000,", ",90000000,"),
            source.replace(",2000,", ",12,3,"),
            source + "other",
            source.replace("windows", "unknown"),
        ):
            with self.assertRaises(ValueError):
                probe.decode(raw.encode())
        mixed = probe.decode(source.replace("windows", "wine", 1).encode())
        with self.assertRaises(ValueError):
            probe.summarize(mixed, 2, False)

    def test_cli_and_non_overwrite(self):
        with tempfile.TemporaryDirectory() as d:
            raw = Path(d) / "测试.csv"
            out = Path(d) / "输出.json"
            raw.write_text(csv_data(runtime="wine"), encoding="utf-8-sig")
            cmd = [
                sys.executable,
                "-B",
                probe.__file__,
                "--csv",
                raw,
                "--rounds",
                "2",
                "--out",
                out,
            ]
            subprocess.run(cmd, check=True, capture_output=True)
            observed = json.loads(out.read_bytes())
            self.assertIsNone(observed["launched"])
            self.assertEqual(observed["runtime"], "wine")
            self.assertEqual(observed["tasks"]["10MiB"]["time_ms"]["paint"]["n"], 2)
            self.assertNotEqual(
                subprocess.run(cmd, check=False, capture_output=True).returncode, 0
            )
            self.assertEqual(observed, json.loads(out.read_bytes()))

    def test_launch_contract_and_result_checks(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            args = SimpleNamespace(
                run=root / "路径 one.exe",
                probe=root / "test.exe",
                rounds=1,
                stages=True,
            )
            args.run.touch()
            args.probe.touch()
            identity = {"edition": "Full"}
            fixture = csv_data(1, stages=True).encode()
            version = SimpleNamespace(major=10, minor=0, build=0)
            with (
                patch.object(sys, "platform", "win32"),
                patch.object(
                    sys, "getwindowsversion", create=True, return_value=version
                ),
                patch.object(probe, "check_inputs") as checked,
                patch.object(subprocess, "run") as run,
            ):
                checked.return_value = identity
                run.return_value = SimpleNamespace(stdout=fixture)
                data, record = probe.launch(args)
                self.assertEqual(data, fixture)
                self.assertEqual(record["system"], [10, 0, 0])
                self.assertEqual(checked.call_count, 2)
                command = run.call_args.args[0]
                self.assertEqual(command[2:], ["1", "--stages"])
                self.assertTrue(run.call_args.kwargs["check"])
                self.assertFalse(Path(run.call_args.kwargs["cwd"]).exists())
                checked.side_effect = [identity, {"edition": "Lite"}]
                with self.assertRaises(ValueError):
                    probe.launch(args)
                checked.side_effect = None
                run.side_effect = subprocess.CalledProcessError(1, command)
                with self.assertRaises(subprocess.CalledProcessError):
                    probe.launch(args)

    def test_launch_rejects_unrecognized_inputs(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            info = root / "docs/measurements/2026-12-29-windows-x64-0.2.0.json"
            info.parent.mkdir(parents=True)
            program = root / "Violet.exe"
            watcher = root / "observer.exe"
            program.write_bytes(b"fixture")
            watcher.write_bytes(b"observer")
            proof = {
                "probe": probe.fingerprint(watcher),
                "editions": {"Lite": {"exe": probe.fingerprint(program)}},
            }
            info.write_text(json.dumps(proof))
            with patch.object(probe, "ROOT", root):
                self.assertEqual(
                    probe.check_inputs(program, watcher)["edition"], "Lite"
                )
                with self.assertRaises(ValueError):
                    probe.check_inputs(watcher, program)
                watcher.write_bytes(b"changed")
                with self.assertRaises(ValueError):
                    probe.check_inputs(program, watcher)


if __name__ == "__main__":
    unittest.main()
