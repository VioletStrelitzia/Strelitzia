"""Drain a Wine child while waiting for its own exit, independent of pipe EOF."""

import os
import subprocess
import time


def finish(process, monitor, log, timeout):
    """Capture trailing output from the single registered pipe, including panics.

    Some processes started by Wine can inherit a write handle. After our
    process exits its writes are already in the pipe. Drain those without
    waiting for unrelated holders to close their handles.
    """
    deadline = time.monotonic() + timeout
    while True:
        code = process.poll()
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise subprocess.TimeoutExpired(process.args, timeout)
        ready = monitor.select(0 if code is not None else min(0.025, remaining))
        if not ready:
            if code is not None:
                return code
            continue
        ((entry, _),) = ready
        block = os.read(entry.fd, 65536)
        if not block:
            return process.wait(timeout=max(0, deadline - time.monotonic()))
        log.extend(block)
