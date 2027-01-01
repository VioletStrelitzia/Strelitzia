"""Opt-in presentation feedback on a real Wayland surface, without desktop automation.
Use only with a diagnostic build. No global keyboard events or screen capture.
"""

import argparse
import json
import os
import re
import subprocess
import tempfile
import time
from pathlib import Path

from frame_samples import stages, summary, timestamps


def offsets():
    result = {}
    for clock in (
        time.CLOCK_REALTIME,
        time.CLOCK_MONOTONIC,
        time.CLOCK_MONOTONIC_RAW,
        time.CLOCK_BOOTTIME,
    ):
        a = time.time_ns()
        b = time.clock_gettime_ns(clock)
        result[clock] = ((a + time.time_ns()) // 2 - b) // 1000
    return result


def analyze(raw, before, after):
    log = re.sub(r"\x1b\[[0-9;]*m", "", raw)
    stamp = re.search(r"violet-present clock=(\d+)", log)
    if not stamp or int(stamp[1]) not in before:
        raise RuntimeError("No supported wp_presentation clock")
    clock = int(stamp[1])
    if abs(before[clock] - after[clock]) > 500:
        raise ValueError("Clock offset drifted")
    offset = (before[clock] + after[clock]) // 2
    stamps, delivered, discarded = timestamps(log)
    if not delivered:
        raise ValueError(
            f"No confirmed frame ({len(discarded)} discarded). Check surface visibility. No latency result."
        )
    triggers = [t for t, k, _ in stamps if k == "surface"]
    if len(triggers) != 40:
        raise ValueError(
            f"Expected 40 actions in an isolated window, saw {len(triggers)}"
        )
    rows = stages(
        log,
        [
            {
                "kind": "input" if i < 12 else "scroll",
                "wall": t,
                "clock": t - offset,
                "stop": triggers[i + 1],
            }
            for i, t in enumerate(triggers[:24])
        ],
    )

    def count(stage, start):
        return sum(k == stage and t >= start for t, k, _ in stamps)

    def idle(stage):
        return sum(
            k == stage and 100000 <= t - triggers[-1] < 1100000 for t, k, _ in stamps
        )

    if count("response", triggers[24]) != 16:
        raise ValueError("Incomplete burst")
    burst = {
        "draws": count("draw", triggers[24]),
        "submits": count("submit", triggers[24]),
        "after_draws": idle("draw"),
        "after_submits": idle("submit"),
    }
    periods = sorted(
        {int(x) for x in re.findall(r"violet-present timestamp=\d+ refresh=(\d+)", log)}
    )
    return {
        "rows": rows,
        "summary": summary(rows),
        "burst": burst,
        "clock": clock,
        "period_ns": periods,
        "delivered": len(delivered),
        "discarded": len(discarded),
        "intel": bool(
            re.search(r"Selected GPU adapter: [^\n]*Intel", log, re.IGNORECASE)
        ),
        "software": bool(
            re.search(
                r"Selected GPU adapter: [^\n]*(llvmpipe|lavapipe)", log, re.IGNORECASE
            )
        ),
    }


def measure(exe, enabled):
    socket = Path(os.environ["XDG_RUNTIME_DIR"]) / os.environ["WAYLAND_DISPLAY"]
    if not socket.is_socket():
        raise ValueError("Run inside a Wayland session")
    with tempfile.TemporaryDirectory(prefix="strelitzia-surface-") as tmp:
        d = Path(tmp)
        config = d / "violet-md-native"
        config.mkdir()
        (config / "settings.toml").write_text(
            'restore_session=false\nlanguage="zh-CN"\nwidth="focus"\n'
        )
        note = d / "surface.md"
        text = "ABCDEF · 原位编辑 **数据** 和 $P(x,y)$。\n\n" + "".join(
            f"第 {n} 行  —  {'文本' * (n % 5 + 1)} {n * n}  **问？**正文等测试文字。\n\n"
            for n in range(500)
        )
        note.write_bytes(text.encode())
        env = {
            k: v
            for k, v in os.environ.items()
            if k not in ("DISPLAY", "SSH_AUTH_SOCK", "SSH_ASKPASS", "WAYLAND_SOCKET")
            and not k.startswith(("GPUI_", "VIOLET_", "STRELITZIA_"))
        }
        for k in (
            "HOME",
            "XDG_RUNTIME_DIR",
            "XDG_STATE_HOME",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
            "XDG_DATA_HOME",
        ):
            env[k] = tmp
        env.update(
            WAYLAND_DISPLAY=str(socket),
            VIOLET_WAYLAND_PROBE="1",
            VIOLET_WORK_EVENTS="1",
            VIOLET_TRACE="1",
            VIOLET_INTERACTION_TRACE="1",
            VIOLET_PACE=str(int(enabled)),
            DBUS_SESSION_BUS_ADDRESS="unix:path=/nonexistent-lab-session",
        )
        before = offsets()
        proc = subprocess.run(
            [exe, note],
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            env=env,
            cwd=tmp,
            timeout=9,
            check=True,
        )
        after = offsets()
        if note.read_bytes() != text.encode():
            raise ValueError("Unexpected write to synthetic document")
        result = analyze(proc.stdout.decode(errors="replace"), before, after)
        result["paced"] = enabled
        return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("exe", type=Path)
    parser.add_argument("--reverse", action="store_true")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    if (
        subprocess.check_output([exe, "--profile-name"], timeout=3).strip()
        != b"violet-md-native"
    ):
        raise SystemExit("Expected an isolated diagnostic trial")
    reports = []
    for paced in [args.reverse, not args.reverse]:
        result = measure(exe, paced)
        reports.append(result)
        print(
            paced,
            result["burst"],
            "refresh ns",
            result["period_ns"],
            "intel",
            result["intel"],
            flush=True,
        )
        for key, v in result["summary"].items():
            print(
                key, {k: t[1] for k, t in v.items() if isinstance(t, list)}, flush=True
            )
    args.output.write_text(json.dumps(reports, indent=2) + "\n", encoding="ascii")


if __name__ == "__main__":
    main()
