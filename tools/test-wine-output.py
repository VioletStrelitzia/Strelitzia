"""Test the Linux side of the Windows probe using local pipe fixtures."""

import os
import selectors
import subprocess
import sys
import unittest

from windows.process_log import finish


@unittest.skipUnless(sys.platform.startswith("linux"), "The Wine harness runs on Linux")
class WineOutputTests(unittest.TestCase):
    def child(self, script, *, retain_writer=False):
        read, write = os.pipe()
        self.addCleanup(os.close, read)
        monitor = selectors.DefaultSelector()
        self.addCleanup(monitor.close)
        monitor.register(read, selectors.EVENT_READ)
        child = subprocess.Popen(
            [sys.executable, "-B", "-c", script],
            stdin=subprocess.DEVNULL,
            stdout=write,
            stderr=subprocess.STDOUT,
        )
        if retain_writer:
            # Hold the other end until the assertion completes. Waiting for
            # EOF here would deadlock without the test's explicit timeout.
            self.addCleanup(os.close, write)
        else:
            os.close(write)

        def stop():
            if child.poll() is None:
                child.kill()
            child.wait(timeout=5)

        self.addCleanup(stop)
        return child, monitor

    def test_exit_status_and_trailing_errors_even_if_another_writer_lives(self):
        p, monitor = self.child(
            "import sys; print('panicked after last viewport',file=sys.stderr); sys.exit(7)",
            retain_writer=True,
        )
        log = bytearray(b"ready\n")
        self.assertEqual(finish(p, monitor, log, 2), 7)
        self.assertEqual(log, b"ready\npanicked after last viewport\n")

    def test_large_output_cannot_block_exit(self):
        p, monitor = self.child("import sys; sys.stdout.write('a'*1048576+'end')")
        log = bytearray()
        self.assertEqual(finish(p, monitor, log, 5), 0)
        self.assertEqual(len(log), 1048579)
        self.assertEqual(log[-3:], b"end")

    def test_missing_eof_after_a_clean_exit(self):
        p, monitor = self.child("pass", retain_writer=True)
        self.assertEqual(finish(p, monitor, bytearray(), 2), 0)

    def test_hung_child_does_not_count_as_a_pass(self):
        p, monitor = self.child("import time; time.sleep(5)")
        with self.assertRaises(subprocess.TimeoutExpired):
            finish(p, monitor, bytearray(), 0.05)


if __name__ == "__main__":
    unittest.main()
