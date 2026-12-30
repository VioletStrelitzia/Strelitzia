"""Render the small, self-contained Chinese performance companion for Violet 0.2."""

import argparse
import json
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
DOCS = HERE.parent / "docs"
LABELS = {
    "warm/Empty/pss_mib": "空窗内存 · 常规",
    "cold/Empty/pss_mib": "空窗内存 · 冷副本",
    "cold-fresh/Empty/pss_mib": "空窗内存 · 冷副本与空缓存",
    "warm/Empty/ready_ms": "空窗首绘 · 常规",
    "cold/Empty/ready_ms": "空窗首绘 · 冷副本",
    "cold/Gradient descent.md/ready_ms": "Markdown 可编辑 · 冷副本",
    "cold/TenMiB.txt/ready_ms": "10 MiB 文本可编辑 · 冷副本",
    "warm-visible/Empty/pixels_ms": "文字可见 · 常规",
    "cold-visible/Empty/pixels_ms": "文字可见 · 冷副本",
    "tabs/different/6000x10/latency_ms": "十篇长笔记间切换",
    "scroll/table/frame_ms": "万行表格滚动 · 整帧",
    "keyboard/source.md/latency_ms": "折行源码连续输入",
    "trajectory/repeating/large-history.jsonl/ready_ms": "109 MiB 轨迹 · 完整首屏",
    "trajectory/repeating/large-history.jsonl/pss_mib": "109 MiB 轨迹 · 首屏内存",
}
STAGES = {
    "opened_ms": "窗口就绪",
    "ready_ms": "应用内首绘",
    "gpu_submit_ms": "首次 GPU 提交",
    "swapchain_ms": "交换链呈现调用",
    "presentation_ms": "合成器首次呈现",
    "pixels_ms": "外部文字可见",
}


def sessions(report):
    out = {}
    for name in ("release", "development"):
        session = report["long_sessions"][name]
        run = next(r for r in session["runs"] if r["tabs"] == 100)
        if not run.get("passed") or run["edit_seconds"] < 7200:
            raise ValueError("A completed two-hour session is required")
        if (
            name == "release"
            and session["sha256"] != report["images"]["current"]["sha256"]
        ):
            raise ValueError("Different executable in final soak")
        rows = [
            {
                "time": s["elapsed_s"],
                "label": s["label"],
                "pss": s["pss"] / 1024,
                "swap": s["swap"] / 1024,
                "documents": s["ledger"]["loaded"],
            }
            for s in run["samples"]
        ]
        out[name] = {
            "cycles": run["cycles"],
            "seconds": run["edit_seconds"],
            "rows": rows,
        }
    return out


def startup(report):
    """Keep original service levels distinct from the 14 stretch goals."""
    goals = {
        "empty_25_mib_and_60_ms": "空窗 ≤25 MiB 且首绘 ≤60 ms",
        "Gradient descent.md_70_ms": "Markdown 可编辑 ≤70 ms",
        "TenMiB.txt_70_ms": "10 MiB 文本可编辑 ≤70 ms",
    }
    by_mode = {}
    extra = report["controls"]["lite-confirmation"]
    if extra["images"] != {
        "baseline": report["qa"]["images"]["full"],
        "current": report["qa"]["images"]["lite"],
    }:
        raise ValueError(
            "Expected the two released editions for the empty-window control"
        )
    for mode in ("warm", "cold"):
        counts = report["acceptance"]["combined_startup_rates"][mode]
        trials = [[], []]
        for index, build in enumerate(("baseline", "current")):
            for run in extra["runs"]:
                for row in run["samples"]:
                    if (
                        row["round"]
                        and row["build"] == build
                        and ("executable_pages_before" in row) == (mode == "cold")
                    ):
                        trials[index].append(
                            row["pss"] <= 25 * 1024 and row["paint_ms"] <= 60
                        )
            if (
                not trials[index]
                or sum(trials[index]) != extra["combined_25MiB_60ms"][mode][build]
            ):
                raise ValueError("Empty-window pass count does not match the samples")
        by_mode[mode] = {
            "goals": [
                [label, counts["baseline"][k], counts["current"][k]]
                for k, label in goals.items()
            ],
            "editions": [[sum(group), len(group)] for group in trials],
        }
    return by_mode


def scrolling(report):
    result = {}
    for mode in ("content", "inside", "later"):
        control = report["controls"]["scroll_state_" + mode]
        if control["images"] != report["images"]:
            raise ValueError("Scrolling control differs from release comparison")
        rows = [row for run in control["runs"] for row in run["samples"]]
        if any(r["state_diagnostic"]["mode"] != mode for r in rows):
            raise ValueError("Mismatched background activity in scrolling control")
        values = control["summary"]["scroll/table/frame_ms"]
        for label, stats in values.items():
            current = [r for r in rows if r["build"] == label]
            if (
                len(current) != 2
                or sum(len(r["frame_us"]) for r in current) != stats["n"]
            ):
                raise ValueError("Expected both orders and all frames")
            if mode == "content" and any(
                len(r["state_diagnostic"]["writes_at_us"]) != 48 for r in current
            ):
                raise ValueError("Missing background writes")
        result[mode] = values
    return result


def cache_comparison(report):
    data = report["cache_pressure"]
    if data["sha256"] != report["images"]["current"]["sha256"]:
        raise ValueError("Different executable in cache-pressure results")
    return [
        {
            "mib": int(label),
            "pss": median(run["revisited_pss_mib"]),
            "first": run["first_ms"],
            "evictions": sum(run["evictions"]),
        }
        for label, run in sorted(data["summary"].items(), key=lambda item: int(item[0]))
    ]


def model(report):
    summary = report["summary"]
    targets = report["acceptance"]["targets"]
    if targets.keys() != LABELS.keys():
        raise ValueError("The goal set changed. Update the report labels")
    metrics = [
        {
            "label": label,
            "stat": targets[key]["statistic"],
            "goal": targets[key]["goal"],
            "unit": "MiB" if key.endswith("_mib") else "ms",
            **summary[key],
        }
        for key, label in LABELS.items()
    ]
    stages = {
        mode: [
            [label, data["median"], data["n"]]
            for key, label in STAGES.items()
            if (data := summary.get(mode + "-visible/Empty/" + key, {}).get("current"))
        ]
        for mode in ("warm", "cold")
    }
    return {
        "date": report["date"],
        "startup": startup(report),
        "scroll": scrolling(report),
        "pressure": cache_comparison(report),
        "metrics": metrics,
        "stages": stages,
        "sessions": sessions(report),
        "device": report["gpu"].replace('"', ""),
        "passed": report["acceptance"]["met"],
        "image": report["images"]["current"]["sha256"],
    }


def render(report_file, destination):
    doc = json.loads(report_file.read_bytes())
    # Keep a sample or a summary object on one line, without altering
    # punctuation that happens to occur inside an encoded string.
    encoder = json.JSONEncoder(
        ensure_ascii=False, separators=(",", ":"), allow_nan=False
    )
    tokens = []
    for token in encoder.iterencode(model(doc)):
        if token == "," and tokens[-1] in ("}", "]"):
            token = ",\n"
        tokens.append(token)
    content = "\n" + "".join(tokens) + "\n"
    template = (HERE / "dashboard.html").read_text("utf-8")
    if template.count("@@VIOLET_DATA@@") != 1:
        raise ValueError("Invalid template")
    result = template.replace("@@VIOLET_DATA@@", content.replace("<", r"\u003c"))
    destination.write_text(result, encoding="utf-8")
    print(destination.name, len(result.encode()), "bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--out", type=Path, default=DOCS / "performance-0.2.0.html")
    options = parser.parse_args()
    render(options.source, options.out)
