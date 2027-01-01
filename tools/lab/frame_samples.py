"""Join application stages and presentation feedback for isolated, spaced events.

Each event must contain exactly one measured input. Never assign a dropped
or superseded frame another frame's feedback. Relative microseconds only.
"""

import datetime
import re
import statistics


def timestamps(log):
    stamps = []
    delivered = {}
    discarded = set()
    for line in log.splitlines():
        if m := re.match(r"violet-frame (\w+) us=(\d+) ticket=(\d+)", line):
            stamps.append((int(m[2]), m[1], int(m[3])))
        elif m := re.match(
            r"violet-present timestamp=(\d+) refresh=\d+ frame=(\d+)", line
        ):
            delivered[int(m[2])] = int(m[1]) // 1000
        elif m := re.match(r"violet-present discarded frame=(\d+)", line):
            discarded.add(int(m[1]))
        elif m := re.match(r"(\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d+)Z", line):
            at = round(
                datetime.datetime.fromisoformat(m[1] + "+00:00").timestamp() * 1e6
            )
            for marker, name in (
                ("surface input step=", "surface"),
                ("editor response kind=", "response"),
                ("viewport shaped=", "viewport"),
                ("Markdown timing ", "parse"),
                (" handled handler_us=", "handler"),
            ):
                if marker in line:
                    stamps.append((at, name, line))
                    break
    return stamps, delivered, discarded


def counter(line, key):
    m = re.search(r"\b" + key + r"=(\d+)", line)
    if not m:
        raise ValueError("Missing counter " + key)
    return int(m[1])


def stages(log, events):
    stamps, delivered, discarded = timestamps(log)
    rows = []
    for event in events:
        base = event["wall"]
        group = [
            (t - base, k, value) for t, k, value in stamps if base <= t < event["stop"]
        ]

        def select(name, lower=0, group=group):
            return [(t, v) for t, k, v in group if k == name and t >= lower]

        if len(select("response")) != 1 or len(select("handler")) != 1:
            raise ValueError(
                "Missing or coalesced event. Keep the probe visible and use spaced samples."
            )
        ((end, line),) = select("response")
        if not re.search('kind="?' + event["kind"] + r'"? ', line):
            raise ValueError("Unexpected input order")
        dispatch = end - counter(line, "delta_us")
        ((handled, handler),) = select("handler")
        draws = [t for t, _ in select("draw", handled) if t <= end]
        if not draws or not select("viewport", end):
            raise ValueError("Unattributed viewport paint")
        started = draws[-1]
        _, view = select("viewport", end)[0]
        renderer = [
            (t, k)
            for t, k, _ in group
            if t >= end and k in ("draw", "render", "submit", "present")
        ]
        if [k for _, k in renderer[:3]] != ["render", "submit", "present"]:
            raise ValueError("Paint superseded or frame not submitted")
        render, submit, present = [t for t, _ in renderer[:3]]
        row = {k: v for k, v in event.items() if k not in ("clock", "wall", "stop")}
        row.update(
            dispatch=dispatch,
            handler=counter(handler, "handler_us"),
            wait=started - handled,
            draw=started,
            paint_end=end,
            viewport=counter(view, "paint_us"),
            shaped=counter(view, "shaped"),
            layout=counter(view, "layout_us"),
            render=render,
            submit=submit,
            present=present,
            gpu_encode=submit - render,
            swap=present - submit,
            draws=len(select("draw")),
            presents=len(select("present")),
            early=bool(select("wake")),
            key_up_draw=bool(select("key_up_draw")),
        )
        callbacks = [ticket for t, ticket in select("feedback", render) if t <= submit]
        if callbacks:
            (ticket,) = callbacks
            row["discarded"] = ticket in discarded
            row["feedback"] = (
                delivered[ticket] - event["clock"] if ticket in delivered else None
            )
        if event["kind"] == "input":
            parses = select("parse")
            if len(parses) == 1:
                done, stats = parses[0]
                row.update(
                    parse_done=done,
                    parse=counter(stats, "parse_us"),
                    queue=counter(stats, "queue_us"),
                )
                row["before_queue"] = done - row["parse"] - row["queue"] - dispatch
            row["parse_count"] = len(parses)
        rows.append(row)
    return rows


def summary(rows):
    def describe(values):
        return [min(values), statistics.median(values), max(values)]

    out = {}
    for kind in ("input", "scroll"):
        group = [r for r in rows if r["kind"] == kind]
        out[kind] = {
            "events": len(group),
            "visible_count": sum(r.get("visible") is not None for r in group),
        }
        for key in (
            "dispatch",
            "handler",
            "wait",
            "viewport",
            "layout",
            "paint_end",
            "parse",
            "queue",
            "parse_done",
            "before_queue",
            "gpu_encode",
            "submit",
            "swap",
            "present",
            "feedback",
            "visible",
            "poll",
            "gap",
        ):
            values = [r[key] for r in group if r.get(key) is not None]
            if values:
                out[kind][key] = describe(values)
    return out
