"""Offline evidence contracts. Generation never scans the workstation for datasets."""

import hashlib
import json
import re
import shlex
import sys
import tomllib
import unicodedata
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[2]
DOCS = ROOT / "docs"
TOPICS = DOCS / "research"
DATA = DOCS / "measurements"
INDEX = TOPICS / "catalog.toml"
DASH = DOCS / "performance/dashboard.html"
STATUSES = {"采用", "部分采用", "试验", "否决", "暂缓", "已替代"}
DOC_AREAS = {
    "markdown-edits",
    "markdown-memory",
    "markdown-resume",
    "markdown-engine",
    "markdown-validation",
    "rendering",
    "document-reading",
    "text-editing",
    "caching",
    "search",
    "binary-size",
    "evaluation",
}
EVIDENCE = {"0": "外部思路", "1": "原理与适用性", "2": "独立实验", "3": "桌面操作", "4": "发行验收"}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def local(base, rel):
    f = base / rel
    normalized = f.resolve()
    require(
        not Path(rel).is_absolute()
        and normalized.is_relative_to(ROOT)
        and not normalized.is_relative_to(ROOT / "target")
        and not normalized.is_relative_to(ROOT / "dist")
        and normalized.exists(),
        f"Missing or private local path in {base.name}: {rel}",
    )
    return normalized


def source_symbol(reference, test=False):
    rel, _, symbol = reference.partition("#")
    file = local(ROOT, rel)
    require(symbol.isidentifier(), f"Expected a symbol: {reference}")
    t = file.read_text("utf-8")
    definition = re.search(
        r"\b(?:fn|def|class|struct|enum|trait)\s+" + re.escape(symbol) + r"\b", t
    )
    require(definition, f"Missing code symbol: {reference}")
    if test and file.suffix == ".rs" and file.name != "pdfium_probe.rs":
        require(
            "#[test]" in t[max(0, definition.start() - 240) : definition.start()],
            f"Missing test attribute: {reference}",
        )


def approved():
    """Explicit digests prevent accidentally sweeping new files or directories into a release."""
    items = {}
    for line in (TOPICS / "public.sha256").read_text("utf-8").splitlines():
        digest, name = line.split("  ", 1)
        require(
            re.fullmatch(r"[0-9a-f]{64}", digest)
            and Path(name).name == name
            and "/" not in name
            and "\\" not in name
            and name not in items,
            "Malformed evidence manifest",
        )
        items[name] = digest
    require(
        {p.name for p in DATA.iterdir()} == items.keys(), "Unreviewed measurement file or directory"
    )
    for name, digest in items.items():
        file = DATA / name
        require(
            not file.is_symlink()
            and file.is_file()
            and hashlib.sha256(file.read_bytes()).hexdigest() == digest,
            f"Changed measurement needs explicit review: {name}",
        )
    return items


def validate_catalog(catalog):
    require(catalog["schema"] == 1, "Unknown catalog version")
    commands = catalog["commands"]
    for key, line in commands.items():
        argv = shlex.split(line)
        require(argv[0] in ("python3", "cargo") and len(argv) > 2, f"Unknown command: {key}")
        if argv[0] == "python3":
            local(ROOT, argv[2])
            if argv[2] == "tools/dev.py":
                require(
                    argv[3]
                    in (
                        "doctor",
                        "check",
                        "replay",
                        "probe",
                        "quick",
                        "reading-flow",
                        "md-diff",
                        "md-replay",
                        "md-latency",
                        "text-kernel",
                        "md-profile",
                        "md-large",
                        "md-report",
                    ),
                    f"Unknown action: {key}",
                )
                if argv[3]=="text-kernel":
                    require(argv[4:]==["--extended"],"Use the full public text kernel fixtures")
                    source_symbol("tools/lab/text_kernel.py#measure")
                if argv[3].startswith("md-"):
                    valid = {
                        "md-diff": (["--ci", "--optimized"], "markdown.py#diff"),
                        "md-replay": ([], "markdown.py#replay"),
                        "md-latency": ([], "md_latency.py#main"),
                        "md-profile": ([], "md_profile.py#profile"),
                        "md-report": (["--archived"], "md_report.py#report"),
                        "md-large": ([], "md_large.py#large"),
                    }
                    flags, entry = valid[argv[3]]
                    require(argv[4:] == flags, "Unrecognized arguments to " + key)
                    source_symbol("tools/lab/" + entry)
                if argv[3] == "reading-flow":
                    require(len(argv) == 4, "The public flow must use the local build")
                    source_symbol("tools/lab/reading_flow.py#verify")
                if argv[3] in ("check", "quick"):
                    require(
                        len(argv) == 5
                        and argv[4]
                        in (
                            "reader",
                            "search",
                            "edit",
                            "trace",
                            "data",
                            "app",
                            "workbench",
                            "markdown",
                        ),
                        f"Unknown check: {key}",
                    )
        else:
            package = argv[argv.index("-p") + 1]
            manifest = local(ROOT, "crates/" + package + "/Cargo.toml")
            for flag, folder in (("--test", "tests"), ("--example", "examples")):
                if flag in argv:
                    file = local(manifest.parent, folder + "/" + argv[argv.index(flag) + 1] + ".rs")
                    if flag == "--test" and argv[argv.index(flag) + 2] != "--":
                        require(
                            argv[argv.index(flag) + 2] in file.read_text("utf-8"),
                            f"Missing selector: {key}",
                        )
    ids = set()
    for item in catalog["study"]:
        k = item["id"]
        require(re.fullmatch(r"[a-z0-9-]+", k) and k not in ids, f"Invalid or duplicate study: {k}")
        ids.add(k)
        require(item["topic"] in DOC_AREAS, f"Unknown topic: {k}")
        topic = local(TOPICS, item["topic"] + ".md")
        require(f' id="{k}"' in topic.read_text("utf-8"), f"Missing topic anchor: {k}")
        require(
            item["status"] in STATUSES and str(item["level"]) in EVIDENCE, f"Invalid status: {k}"
        )
        require(
            all(item[s] for s in ("name", "finding", "revisit", "sources")),
            f"Incomplete decision: {k}",
        )
        require(item["command"] in commands, f"No check: {k}")
        for url in item["sources"]:
            where = urlsplit(url)
            require(
                where.scheme == "https"
                and where.hostname
                and not where.username
                and not where.password,
                f"Invalid public attribution: {k}",
            )
        if item["level"] or item["status"] in ("采用", "部分采用"):
            source_symbol(item["code"])
            source_symbol(item["test"], True)
        if item["level"] >= 2:
            file, _, key = item["evidence"].partition("#")
            evidence = local(DATA, file)
            require(
                evidence.parent == DATA and key in json.loads(evidence.read_bytes()),
                f"Missing evidence field: {k}",
            )
        if item["level"] == 4:
            require(
                re.fullmatch("[a-f0-9]{64}", item.get("program_sha256", "")),
                f"Missing shipped image: {k}",
            )
    for item in catalog["study"]:
        if item["status"] == "已替代":
            require(item.get("successor") in ids - {item["id"]}, "Missing successor")
    return catalog["study"]


def clean_md(source):
    # Ignore example blocks. Inline code may itself be a relative link label.
    return re.sub(r"(?ms)^(\x60{3,}|~{3,})[^\n]*\n.*?^\1[ \t]*$", "", source)


def anchors(source):
    clean = clean_md(source)
    found = set(re.findall(r'<a\s+(?:name|id)=["\x27]([^"\x27]+)', clean))
    for title in re.findall(r"^#{1,6}\s+(.+?)\s*$", clean, re.MULTILINE):
        title = re.sub(r"<[^>]+>", "", title)
        title = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", title)
        slug = "".join(
            c for c in title.lower() if c in " -_" or unicodedata.category(c)[0] in "LNM"
        )
        found.add(slug.replace(" ", "-"))
    return found


def links():
    checked = 0
    lookup = {}
    docs = [*ROOT.glob("*.md"), *DOCS.rglob("*.md"), *(ROOT / "crates").rglob("*.md")]
    for file in docs:
        content = clean_md(file.read_text("utf-8"))
        links = re.findall(r"\]\(([^)\n]+)\)", content)
        links += re.findall(r'<(?:img|a)\s+[^>]*(?:src|href)="([^"]+)"', content)
        for link in links:
            link = link.strip().strip("<>")
            if link.startswith(("https://", "http://", "mailto:")):
                continue
            if link.startswith(("file:", "/", "C:\\", "\\\\")):
                raise ValueError("Non-portable link in " + file.name)
            path, _, anchor = link.partition("#")
            dest = local(file.parent, unquote(path)) if path else file
            if anchor and dest.suffix == ".md":
                if dest not in lookup:
                    lookup[dest] = anchors(dest.read_text("utf-8"))
                require(unquote(anchor) in lookup[dest], f"Broken anchor in {file.name}: {link}")
            checked += 1
    return checked


def topic_url(study):
    """Link to the actual Markdown heading. Raw HTML IDs have inconsistent host prefixes."""
    name = study["topic"] + ".md"
    text = (TOPICS / name).read_text("utf-8")
    _, after = text.split('<a id="' + study["id"] + '"></a>', 1)
    row = after.strip().splitlines()[0]
    if row.startswith("#"):
        (target,) = anchors(row)
        return name + "#" + target
    return name


def render_index(catalog):
    out = [
        "# 研究地图 · Research atlas",
        "",
        "[技术手册](../README.md) · [架构](../architecture.md) · [离线仪表板](../performance/dashboard.html) · [双引擎对照](../performance/markdown-engine.html) · [English](../engineering/english.md)",
        "",
        "按问题维护专题。证据等级只说明验证走到了哪一步。每个结论的适用条件和复查理由见下方记录。",
        "",
        "  ·  ".join(f"**E{k}** {v}" for k, v in EVIDENCE.items()),
        "",
        "| 问题 | 证据 | 决定 | 最小复查 |",
        "|---|---|---|---|",
    ]
    for study in catalog["study"]:
        url = topic_url(study)
        out.append(
            f"| [{study['name']}]({url}) | E{study['level']} | {study['status']} | "
            + chr(96)
            + catalog["commands"][study["command"]]
            + chr(96)
            + " |"
        )
    out += ["", "## 从结论追到代码", ""]
    for s in catalog["study"]:
        evidence = []
        for name, key in (("实现", "code"), ("验证", "test")):
            file, _, sym = s[key].partition("#")
            evidence.append(f"[{name} · {sym}](../../{file})")
        if "evidence" in s:
            file, _, key = s["evidence"].partition("#")
            evidence.append(f"[记录 · {key}](../measurements/{file})")
        evidence += [f"[来源 {n}]({link})" for n, link in enumerate(s["sources"], 1)]
        out += [
            f"### {s['name']}",
            "",
            s["finding"] + " 复查条件为" + s["revisit"],
            "",
            " · ".join(evidence),
            "",
        ]
    out += [
        "---",
        "",
        "根据 [catalog.toml](catalog.toml) 生成。更新方法见[证据治理](../engineering/research.md)。",
        "",
    ]
    return "\n".join(out)


def markdown_profile():
    from .md_profile import GOALS, summarize

    raw = json.loads((DATA / "2027-01-01-markdown-profile.json").read_bytes())
    for key in ("primary", "confirmation", "before_sharing_consumer"):
        record = raw[key]
        require(summarize(record["pairs"]) == record["summary"], "Markdown summary drift")
    primary = raw["primary"]
    require(
        all(primary["programs"][k] == v for k, v in raw["confirmation"]["programs"].items()),
        "Inconsistent Markdown confirmation",
    )
    # Embed only the series displayed on the dashboard. Keep a row together
    # so each metric and its observations can be reviewed in one diff.
    metrics = {}
    for group, op, _ in GOALS:
        name = f"{group}_{op}"
        timing = primary["summary"]["native"][name]
        metrics[name] = {
            "median": {k: t[name]["median"] for k, t in primary["summary"].items()},
            "goal_ms": timing["goal_ms"],
            "samples": [n for p in primary["pairs"] for n in p["native"][group][op]],
        }
    metrics["heap"] = {
        k: [
            v["mixed"]["parser"]["peak_bytes"],
            v["mixed"]["document"]["peak_bytes"],
            v["mixed"]["document"]["result_bytes"],
        ]
        for k, v in primary["heap"].items()
    }
    return metrics


def model(catalog):
    sys.path.insert(0, str(ROOT / "benchmarks"))
    import replay

    report = json.loads((DATA / "2026-12-31-replay.json").read_bytes())
    require(report["startup"] == replay.replay_history(), "Changed historical scorecard")
    require(report["trace"] == replay.synthetic(), "Wrong replay fixture")
    rows = replay.parse(report["trace"])
    for policy in replay.POLICIES:
        require(
            replay.simulate(rows, policy, report["budget_bytes"]) == report["simulations"][policy],
            f"Replay differs: {policy}",
        )
    pages = json.loads((DATA / "2026-12-31-reading-research.json").read_bytes())
    gray = pages["gray"]
    total = sum(o["width"] * o["height"] * o["pages"] for o in gray["observations"])
    require(
        total == gray["gray_bytes"] and total * 4 == gray["bgra_bytes"],
        "Incorrect raster byte claim",
    )
    return {
        "studies": [
            {
                **{k: s[k] for k in ("id", "topic", "name", "level", "status", "finding")},
                "href": topic_url(s),
            }
            for s in catalog["study"]
        ],
        "gray": gray,
        "batch": pages["batch"],
        "startup": report["startup"],
        "sim": {
            str(n): {k: replay.simulate(rows, k, n << 20) for k in replay.POLICIES}
            for n in (4, 8, 12, 16, 24, 32)
        },
    }


def verify(write=False):
    reports = approved()
    data = tomllib.loads(INDEX.read_text("utf-8"))
    studies = validate_catalog(data)
    from .md_report import ARCHIVED, html, script_data

    payload = script_data(model(data))
    template = (Path(__file__).parent / "dashboard.html").read_text("utf-8")
    require(template.count("@@LAB@@") == template.count("@@MD@@") == 1, "Missing dashboard slot")
    profile = markdown_profile()
    metrics = ",\n".join(f" {json.dumps(k)}: {json.dumps(v)}" for k, v in profile.items())
    template = template.replace("@@MD@@", metrics.replace("<", r"\u003c"))
    kernel = html(json.loads(ARCHIVED.read_bytes()))
    outputs = {
        TOPICS / "README.md": render_index(data),
        DASH: template.replace("@@LAB@@", payload),
        DASH.with_name("markdown-engine.html"): kernel,
    }
    for path, content in outputs.items():
        if write:
            path.parent.mkdir(exist_ok=True, parents=True)
            path.write_text(content, encoding="utf-8", newline="\n")
        require(
            path.is_file() and path.read_text("utf-8") == content,
            f"Stale {path.name}. Run python3 tools/dev.py research --write",
        )
    count = links()
    print(
        f"OK · {len(studies)} studies · {len(reports)} public files · {count} local links · replay verified"
    )
