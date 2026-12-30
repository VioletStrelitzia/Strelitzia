"""The 0.2 workstation targets. Never use warmed, staged or pixel runs interchangeably."""

from collections import defaultdict

# Key, controlling statistic, upper bound, minimum sample count.
GOALS = (
    ("warm/Empty/pss_mib", "median", 19, 50),
    ("cold/Empty/pss_mib", "median", 20, 50),
    ("cold-fresh/Empty/pss_mib", "median", 25, 1),
    ("warm/Empty/ready_ms", "median", 30, 50),
    ("cold/Empty/ready_ms", "median", 38, 50),
    ("cold/Gradient descent.md/ready_ms", "median", 50, 50),
    ("cold/TenMiB.txt/ready_ms", "median", 55, 50),
    ("warm-visible/Empty/pixels_ms", "median", 70, 1),
    ("cold-visible/Empty/pixels_ms", "median", 80, 1),
    ("tabs/different/6000x10/latency_ms", "median", 2.5, 10),
    ("scroll/table/frame_ms", "p99", 2.5, 100),
    ("keyboard/source.md/latency_ms", "p99", 2.5, 100),
    ("trajectory/repeating/large-history.jsonl/ready_ms", "median", 150, 1),
    ("trajectory/repeating/large-history.jsonl/pss_mib", "median", 145, 1),
)


def count(rows, predicate):
    values = list(rows)
    passed = sum(bool(predicate(r)) for r in values)
    return {
        "met": passed,
        "total": len(values),
        "percent": round(passed * 100 / len(values), 2),
    }


def startups(runs):
    """Require complete pairs from the same run, alternating which image goes first."""
    groups = {}
    for run in runs:
        if run["work"] != "results.json":
            continue
        rows = run["samples"]
        if any(
            r.get("fresh_cache_home") or "pixels" in r or "footprints" in r
            for r in rows
        ):
            continue
        cold = "executable_pages_before" in rows[0]
        label = "cold" if cold else "warm"
        if label in groups:
            raise ValueError(f"Choose one complete {label} series")
        pairs = defaultdict(list)
        for row in rows:
            if ("executable_pages_before" in row) != cold or row.get(
                "executable_pages_before", 0
            ):
                raise ValueError("Mixed or unverified cold samples")
            pairs[row["round"], row["task"]].append(row["build"])
        rounds = max(r["round"] for r in rows)
        tasks = ["Empty", "Gradient descent.md", "TenMiB.txt"]
        if rounds < 50 or len(pairs) != (rounds + 1) * len(tasks):
            raise ValueError(f"Missing {label} measurements")
        for i in range(rounds + 1):
            order = ["current", "baseline"] if i % 2 else ["baseline", "current"]
            for name in tasks:
                if pairs[i, name] != order:
                    raise ValueError(
                        f"Non-alternating or missing pair: {name} round {i}"
                    )
        groups[label] = {}
        for build in ("current", "baseline"):
            samples = [r for r in rows if r["build"] == build and r["round"] > 0]
            rates = {}
            for name in tasks:
                data = [r for r in samples if r["task"] == name]
                if name == "Empty":
                    rates["empty_25_mib_and_60_ms"] = count(
                        data, lambda r: r["pss"] <= 25 * 1024 and r["paint_ms"] <= 60
                    )
                    goal, speed = (20, 38) if cold else (19, 30)
                    rates["empty_joint_goal"] = count(
                        data,
                        lambda r, megabytes=goal, ms=speed: (
                            r["pss"] <= megabytes * 1024 and r["paint_ms"] <= ms
                        ),
                    )
                else:
                    rates[name + "_70_ms"] = count(
                        data, lambda r: r["editable_ms"] <= 70
                    )
            groups[label][build] = rates
    if set(groups) != {"warm", "cold"}:
        raise ValueError("Both regular and private cold series are required")
    return groups


def verify_order(runs):
    """Check both launch orders for each paired interactive workload."""
    forward = ("current", "baseline")
    backward = forward[::-1]
    expected = {"inline.md", "links.md", "source.md", "source.rs", "table", "tabs"}
    orders = defaultdict(list)
    for run in runs:
        pairs = defaultdict(list)
        for sample in run["samples"]:
            if run["work"] == "continuous.json":
                item = (sample["name"], 0)
            elif run["work"] == "viewport.json" and not sample.get("formulas"):
                item = ("table", 0)
            elif (
                run["work"] == "md-tabs.json"
                and sample.get("varied")
                and sample["paragraphs"] == 6000
                and sample["count"] == 10
            ):
                item = ("tabs", sample["round"])
            else:
                continue
            if item[0] in expected:
                pairs[item].append(sample["build"])
        for (work, _), pair in pairs.items():
            if tuple(pair) not in (forward, backward):
                raise ValueError(f"Invalid interactive pair for {work}")
            orders[work].append(tuple(pair))
    for work in sorted(expected):
        group = orders[work]
        if not group or group.count(forward) != group.count(backward):
            raise ValueError(f"Missing opposite launch order for {work}")


def evaluate(report):
    for run in report["runs"]:
        if run["work"] == "viewport.json" and any(
            "state_diagnostic" in sample for sample in run["samples"]
        ):
            raise ValueError("Exclude scroll diagnostic controls from acceptance")
        if run["work"] == "md-tabs.json" and any(
            "tab_stages" in sample for sample in run["samples"]
        ):
            raise ValueError("Exclude tab diagnostic controls from acceptance")
        if run["work"] == "continuous.json" and any(
            "cpu_control" in row or "prepared" in row or row.get("variant")
            for row in run["samples"]
        ):
            raise ValueError("Exclude keyboard diagnostic controls from acceptance")
    result = {"combined_startup_rates": startups(report["runs"]), "targets": {}}
    for label, statistic, goal, minimum in GOALS:
        series = report["summary"].get(label, {})
        if set(series) != {"baseline", "current"}:
            raise ValueError(f"Missing A/B workload: {label}")
        for group in series.values():
            if group["n"] < minimum or group["goal"] != goal:
                raise ValueError(f"Insufficient samples or wrong limit: {label}")
        current = series["current"][statistic]
        previous = series["baseline"][statistic]
        result["targets"][label] = {
            "statistic": statistic,
            "goal": goal,
            "current": current,
            "baseline": previous,
            "delta": round(current - previous, 5),
            "met": current <= goal,
        }
    result["met"] = sum(v["met"] for v in result["targets"].values())
    result["total"] = len(GOALS)
    return result
