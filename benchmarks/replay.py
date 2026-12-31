"""Compare byte-bounded caches using the same numerical references, without opening a window."""

import json
import statistics
import time
from collections import OrderedDict
from dataclasses import asdict, dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REPORT = ROOT / "docs/measurements/2026-12-29-workstation-0.2.0.json"
POLICIES = ("lru", "fifo", "sieve", "s3-fifo", "cost")


@dataclass(frozen=True)
class Request:
    owner: int
    page: int
    size: int
    rebuild_us: int
    visible: bool

    @property
    def key(self):
        return self.owner, self.page


def parse(rows):
    """Reject, rather than redact, unknown fields in public test inputs."""
    if not isinstance(rows, list) or not 1 <= len(rows) <= 100000:
        raise ValueError("Expected 1..100000 numerical references")
    requests = []
    for row in rows:
        if not isinstance(row, list) or len(row) != 5 or any(type(x) is not int for x in row):
            raise ValueError("Expected five integers, never paths or document text")
        owner, page, size, cost, visible = row
        if not (
            0 <= owner < 2**32
            and 1 <= page < 2**32
            and 1 <= size <= 2**30
            and 0 <= cost <= 60_000_000
            and visible in (0, 1)
        ):
            raise ValueError("Out-of-range reference")
        requests.append(Request(owner, page, size, cost, bool(visible)))
    return requests


def synthetic():
    """Two frequently revisited sheets interleaved with a forward/reverse scan."""
    refs = []
    for base in range(1, 43, 7):
        for pg in [
            base,
            base + 1,
            base + 2,
            base + 3,
            base + 2,
            base + 3,
            base + 4,
            base + 5,
            base + 6,
        ]:
            refs.append([1, pg, 960000 if pg % 6 else 3840000, 24000 if pg % 6 else 65000, 1])
        refs.extend(
            [
                [2, 3, 1228800, 61000, 1],
                [2, 4, 1228800, 39000, 0],
                [2, 3, 1228800, 61000, 1],
                [2, 4, 1228800, 39000, 1],
            ]
        )
    return refs


@dataclass
class Result:
    requests: int = 0
    hits: int = 0
    evictions: int = 0
    peak_bytes: int = 0
    peak_entries: int = 0
    modeled_wait_us: int = 0
    rebuilt_bytes: int = 0
    saved_visible_us: int = 0


def simulate(requests, policy, budget):
    """Variable-sized simulations. Each entry stores byte weight, cost and a small use count."""
    if policy not in POLICIES or budget < 1:
        raise ValueError("Invalid policy or budget")
    main, small, ghost = OrderedDict(), OrderedDict(), OrderedDict()
    used = probation = ghost_bytes = 0
    result = Result()
    hand = None

    def evict():
        nonlocal used, probation, ghost_bytes, hand
        if policy == "s3-fifo":
            # An admission into main can trigger another eviction. Ghost entries hold no raster.
            if small and (probation > budget // 10 or not main):
                k, entry = small.popitem(last=False)
                probation -= entry[0]
                if entry[2] >= 2:
                    entry[2] = 0
                    main[k] = entry
                    return
                ghost[k] = entry[0]
                ghost_bytes += entry[0]
                while ghost_bytes > budget - budget // 10 or len(ghost) > 4096:
                    ghost_bytes -= ghost.popitem(last=False)[1]
            else:
                k, entry = main.popitem(last=False)
                if entry[2]:
                    entry[2] -= 1
                    main[k] = entry
                    return
        elif policy == "cost":
            k = min(main, key=lambda key: main[key][1] * (1 + main[key][2]) / main[key][0])
            entry = main.pop(k)
        elif policy == "sieve":
            keys = list(main)
            i = keys.index(hand) if hand in main else 0
            while main[keys[i]][2]:
                main[keys[i]][2] = 0
                i = (i + 1) % len(keys)
            hand = keys[i + 1] if i + 1 < len(keys) else None
            entry = main.pop(keys[i])
        else:
            _, entry = main.popitem(last=False)
        used -= entry[0]
        result.evictions += 1

    for req in requests:
        result.requests += 1
        k = req.key
        queue = small if k in small else main
        if k in queue and queue[k][0] != req.size:
            previous = queue.pop(k)[0]
            used -= previous
            if queue is small:
                probation -= previous
        if k in queue:
            result.hits += 1
            if req.visible:
                result.saved_visible_us += req.rebuild_us
            if policy == "lru":
                main.move_to_end(k)
            else:
                queue[k][2] = min(3, queue[k][2] + 1)
            continue
        if req.visible:
            result.modeled_wait_us += req.rebuild_us
        result.rebuilt_bytes += req.size
        if req.size > budget:
            continue
        while used + req.size > budget:
            evict()
        entry = [req.size, req.rebuild_us, 0]
        if policy == "s3-fifo" and k not in ghost:
            small[k] = entry
            probation += req.size
        else:
            ghost_bytes -= ghost.pop(k, 0)
            main[k] = entry
        used += req.size
        result.peak_entries = max(result.peak_entries, len(small) + len(main))
        result.peak_bytes = max(result.peak_bytes, used)
    return asdict(result)


def replay_history():
    """Re-score original observations. Exclude warmups only when forming paired deltas."""
    import acceptance
    import scorecard

    data = json.loads(REPORT.read_bytes())
    scorecard.verify_samples(data)
    acceptance.verify_order(data["runs"])
    if acceptance.evaluate(data) != data["acceptance"]:
        raise ValueError("Acceptance statistics differ from the evidence")
    samples = next(
        r["samples"]
        for r in data["runs"]
        if r["work"] == "results.json"
        and "executable_pages_before" not in r["samples"][0]
        and len(r["samples"]) == 306
    )
    a, b = [
        [
            row["paint_ms"]
            for row in samples
            if row["task"] == "Empty" and row["round"] and row["build"] == label
        ]
        for label in ("current", "baseline")
    ]
    delta = statistics.median(a) - statistics.median(b)
    blocks = [
        statistics.median(a[i : i + 2]) - statistics.median(b[i : i + 2])
        for i in range(0, len(a), 2)
    ]
    return {
        "version": data["version"],
        "met": data["acceptance"]["met"],
        "goals": data["acceptance"]["total"],
        "warm_empty_delta_ms": delta,
        "blocks": len(blocks),
        "opposite": sum(v * delta < 0 for v in blocks),
        "interval_ms": [min(blocks), max(blocks)],
    }


def run(args):
    if args.history:
        print(json.dumps(replay_history()))
        return
    if args.trace and args.trace.stat().st_size > 8 << 20:
        raise ValueError("Trace exceeds 8 MiB")
    requests = parse(json.loads(args.trace.read_bytes()) if args.trace else synthetic())
    if not 1 <= args.budget_mib <= 512:
        raise ValueError("Budget must be between 1 and 512 MiB")
    for name in POLICIES:
        start = time.perf_counter()
        data = simulate(requests, name, args.budget_mib << 20)
        print(
            json.dumps(
                dict(
                    policy=name,
                    budget_mib=args.budget_mib,
                    simulation_ms=round((time.perf_counter() - start) * 1000, 2),
                    **data,
                )
            )
        )
