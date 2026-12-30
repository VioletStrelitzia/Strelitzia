//! On-demand trace analysis. Projected records remain immutable and all
//! selections are checked against both documents before a navigation jump.
use super::*;
use commands::Kind;
use serde_json::Value;
use std::fmt::Write;
use ws::review::Version;

fn role(r: Role) -> &'static str {
    match r {
        Role::User => "user",
        Role::Assistant => "assistant",
        Role::System => "system",
        Role::Reasoning => "reasoning",
        Role::Call => "call",
        Role::Result => "result",
        Role::Error => "error",
        Role::Event => "event",
    }
}
#[derive(Default)]
pub(super) struct Condition {
    pub text: String,
    roles: Vec<String>,
    tool: String,
    paired: Option<bool>,
    turn: Option<(u32, u32)>,
    errors: Option<bool>,
}
impl Condition {
    pub fn parse(raw: &str) -> Self {
        let mut cond = Self::default();
        let lower = raw.to_lowercase();
        let mut terms = vec![];
        for token in lower.split_whitespace() {
            match token.split_once(':') {
                Some(("role", v)) => cond.roles.extend(v.split(',').map(str::to_owned)),
                Some(("tool", v)) => cond.tool = v.into(),
                Some(("pair", "yes" | "true")) => cond.paired = Some(true),
                Some(("pair", "no" | "false")) => cond.paired = Some(false),
                Some(("error", "yes" | "true")) => cond.errors = Some(true),
                Some(("error", "no" | "false")) => cond.errors = Some(false),
                Some(("turn", v)) => {
                    let (a, b) = v.split_once('-').unwrap_or((v, v));
                    if let (Ok(a), Ok(b)) = (a.parse(), b.parse()) {
                        cond.turn = Some((a, b))
                    } else {
                        terms.push(token)
                    }
                }
                _ => terms.push(token),
            }
        }
        cond.text = if cond.roles.is_empty()
            && cond.tool.is_empty()
            && cond.paired.is_none()
            && cond.turn.is_none()
            && cond.errors.is_none()
        {
            lower
        } else {
            terms.join(" ")
        };
        cond
    }
    pub fn needs_name(&self) -> bool {
        !self.text.is_empty() || !self.tool.is_empty()
    }
    pub fn matches(&self, e: &Item, name: &str) -> bool {
        (self.roles.is_empty() || self.roles.iter().any(|s| s == role(e.role)))
            && self.turn.is_none_or(|(a, b)| (a..=b).contains(&e.turn))
            && self
                .errors
                .is_none_or(|error| error == (e.role == Role::Error))
            && self.paired.is_none_or(|paired| {
                matches!(e.role, Role::Call | Role::Result | Role::Error)
                    && paired == e.pair.is_some()
            })
            && (self.tool.is_empty()
                || matches!(e.role, Role::Call | Role::Result | Role::Error)
                    && name.to_lowercase().contains(&self.tool))
    }
}

fn millis(t: &str) -> Option<i64> {
    // Numeric timestamps have no declared units in arbitrary schemas.
    t.parse::<jiff::Timestamp>()
        .ok()
        .map(|time| time.as_millisecond())
}
#[derive(Default)]
struct Usage {
    input: u64,
    output: u64,
    samples: usize,
    skipped: usize,
    total: Option<u64>,
}
impl Usage {
    fn read(&mut self, row: &str) {
        if row.len() > 256 << 10 {
            self.skipped += 1;
            return;
        }
        if !row.contains("usage") {
            return;
        }
        let Ok(v) = serde_json::from_str::<Value>(row) else {
            return;
        };
        if v.pointer("/payload/type").and_then(Value::as_str) == Some("token_count")
            && let Some(n) = v
                .pointer("/payload/info/total_token_usage/total_tokens")
                .and_then(Value::as_u64)
        {
            self.total = Some(n);
            return;
        }
        let Some(usage) = [
            "/usage",
            "/message/usage",
            "/response/usage",
            "/payload/usage",
        ]
        .iter()
        .find_map(|p| v.pointer(p).filter(|u| u.is_object())) else {
            return;
        };
        let get = |a: &str, b: &str| {
            usage
                .get(a)
                .or_else(|| usage.get(b))
                .and_then(Value::as_u64)
        };
        let input = get("input_tokens", "prompt_tokens");
        let output = get("output_tokens", "completion_tokens");
        if input.is_some() || output.is_some() {
            self.samples += 1;
            self.input = self.input.saturating_add(input.unwrap_or_default());
            self.output = self.output.saturating_add(output.unwrap_or_default());
        }
    }
}

fn summary(t: &Timeline, text: &Rope, redact: bool, cn: bool, stop: &Cancel) -> Option<String> {
    let mut out = String::new();
    let mut counts = BTreeMap::new();
    let mut start = None;
    let mut end = None;
    let mut calls = String::new();
    let mut shown = 0;
    for (i, e) in t.events.iter().enumerate() {
        if i % 128 == 0 && stop.stopped() {
            return None;
        }
        if redact {
            // The allowlist contains only derived ordinals and fixed roles.
            // No free text, names, timestamps, ids, paths or unknown metadata.
            let pair = e
                .pair
                .map_or_else(|| "null".into(), |n| (n + 1).to_string());
            writeln!(
                out,
                r#"{{"role":"{}","content":"[redacted]","turn":{},"record":{},"pair":{pair}}}"#,
                role(e.role),
                e.turn,
                e.record
            )
            .ok()?;
            continue;
        }
        *counts.entry(role(e.role)).or_insert(0usize) += 1;
        let now = e.time(text).as_deref().and_then(millis);
        if let Some(ms) = now {
            start.get_or_insert(ms);
            end = Some(ms);
        }
        if e.role == Role::Call && shown < 1024 {
            let linked = e.pair.map(|n| n as usize);
            let label = linked.map_or_else(|| "—".into(), |n| format!("#{}", n + 1));
            let duration = linked
                .and_then(|n| t.events[n].time(text))
                .as_deref()
                .and_then(millis)
                .zip(now)
                .filter(|(b, a)| b >= a)
                .map_or_else(String::new, |(b, a)| format!("  {} ms", b - a));
            let name = e
                .name(text)
                .unwrap_or_default()
                .replace(['\n', '\r', '\t'], " ");
            writeln!(calls, "#{}  {}  →  {label}{duration}", i + 1, name).ok()?;
            shown += 1;
        }
    }
    if redact {
        return Some(out);
    }
    let mut usage = Usage::default();
    if t.events[0].single_line {
        let mut line = String::new();
        let mut large = false;
        for chunk in text.chunks() {
            if stop.stopped() {
                return None;
            }
            for part in chunk.split_inclusive('\n') {
                large |= line.len() + part.len() > 256 << 10;
                if !large {
                    line.push_str(part)
                }
                if part.ends_with('\n') {
                    if large {
                        usage.skipped += 1
                    } else {
                        usage.read(&line)
                    }
                    line.clear();
                    large = false;
                }
            }
        }
        if large {
            usage.skipped += 1
        } else {
            usage.read(&line)
        }
    } else if text.len_bytes() <= 256 << 10 {
        usage.read(&text.to_string())
    } else {
        usage.skipped += 1
    }
    let tr = |a, b| if cn { a } else { b };
    writeln!(
        out,
        "{}  ·  {} {}  ·  {} {}\n",
        tr("轨迹概览", "Trace summary"),
        t.turns,
        tr("轮", "turns"),
        t.events.len(),
        tr("个事件", "events")
    )
    .ok()?;
    for (r, n) in counts {
        writeln!(out, "{r}  {n}").ok()?;
    }
    if let Some((a, b)) = start.zip(end).filter(|(a, b)| b > a) {
        writeln!(
            out,
            "\n{}  {} ms",
            tr("首末有效时间戳间隔", "First to last timestamp"),
            b - a
        )
        .ok()?;
    }
    if let Some(total) = usage.total {
        writeln!(
            out,
            "{}  {total}",
            tr("最近累计 token 记录", "Last cumulative token count")
        )
        .ok()?;
    }
    if usage.samples > 0 {
        writeln!(
            out,
            "{}  {}\n{}  {}  /  {}  {}",
            tr("显式 usage 记录数", "Explicit usage records"),
            usage.samples,
            tr("输入累计", "Input sum"),
            usage.input,
            tr("输出累计", "Output sum"),
            usage.output
        )
        .ok()?;
        writeln!(
            out,
            "{}",
            tr(
                "重复上报可能重复计入，不能用于结算。",
                "Repeated reports may overlap. Do not use for billing."
            )
        )
        .ok()?;
    }
    if usage.skipped > 0 {
        writeln!(
            out,
            "{}  {}",
            tr("跳过的超长记录", "Oversize records skipped"),
            usage.skipped
        )
        .ok()?
    }
    writeln!(
        out,
        "\n{}  {}/{}\n{}",
        tr("调用配对", "Paired calls"),
        t.pairs,
        t.calls,
        calls
    )
    .ok()?;
    if shown < t.calls {
        writeln!(
            out,
            "… {}",
            tr("仅列出前 1024 次调用", "First 1,024 calls shown")
        )
        .ok()?
    }
    Some(out)
}

fn differences(
    a: (&Timeline, &Rope),
    b: (&Timeline, &Rope),
    path: PathBuf,
    needle: &str,
    stop: &Cancel,
) -> Vec<Hit> {
    // Align only by explicit turn, role and ordinal within that role. Never
    // assume that a call ID from one file identifies a call in another.
    let (left, x) = a;
    let (right, y) = b;
    let query = needle.to_lowercase();
    let mut right_ord = HashMap::new();
    let mut seen = HashMap::new();
    for (i, e) in right.events.iter().enumerate() {
        if stop.stopped() {
            return vec![];
        }
        let n = seen.entry((e.turn, e.role)).or_insert(0usize);
        right_ord.insert((e.turn, e.role, *n), i);
        *n += 1;
    }
    seen.clear();
    let mut hits = vec![];
    let mut matched = vec![false; right.events.len()];
    for (i, e) in left.events.iter().enumerate() {
        if stop.stopped() {
            return vec![];
        }
        let n = seen.entry((e.turn, e.role)).or_insert(0usize);
        let j = right_ord.get(&(e.turn, e.role, *n)).copied();
        *n += 1;
        if let Some(k) = j {
            matched[k] = true;
            let r = &right.events[k];
            if e.kind == r.kind
                && e.name(x) == r.name(y)
                && x.byte_slice(e.range()) == y.byte_slice(r.range())
            {
                continue;
            }
        }
        let label = format!(
            "{} · {}  {}  →  {}",
            e.turn,
            role(e.role),
            e.preview(x, 40),
            j.map_or_else(|| "—".into(), |k| right.events[k].preview(y, 40))
        );
        if !label.to_lowercase().contains(&query) {
            continue;
        }
        hits.push(Hit {
            path: path.clone(),
            line: i + 1,
            score: j.map_or(0, |k| k as u32 + 1),
            label,
        });
        if hits.len() == 512 {
            return hits;
        }
    }
    for (i, e) in right.events.iter().enumerate() {
        if matched[i] {
            continue;
        }
        let label = format!("{} · {}  —  →  {}", e.turn, role(e.role), e.preview(y, 60));
        if !label.to_lowercase().contains(&query) {
            continue;
        }
        hits.push(Hit {
            path: path.clone(),
            line: 0,
            score: i as u32 + 1,
            label,
        });
        if hits.len() == 512 || stop.stopped() {
            break;
        }
    }
    hits
}

pub(crate) struct AnalysisResult {
    path: PathBuf,
    version: Version,
    redact: bool,
    body: String,
}

impl Violet {
    pub(crate) fn summarize_trace(&mut self, redact: bool) {
        if self.current().timeline().is_none() {
            return;
        }
        let doc = self.current().doc.clone();
        let path = self.pane().path.clone();
        let version = self.current().version();
        let cn = self.chinese();
        let stop = Cancel::default();
        self.search = stop.clone();
        if !self.jobs.submit(false, move |out| {
            let Some(s) = doc.snapshot() else { return };
            let Model::Timeline(t) = &s.model else { return };
            if let Some(body) = summary(t, &s.source, redact, cn, &stop)
                && !stop.stopped()
            {
                let _ = out.send_blocking(Event::TraceAnalysis(AnalysisResult {
                    path,
                    version,
                    redact,
                    body,
                }));
            }
        }) {
            self.message = "Search queue busy".into()
        }
    }
    pub(crate) fn analysis_ready(&mut self, report: AnalysisResult, cx: &mut Context<Self>) {
        if self
            .panes
            .get(self.active)
            .is_none_or(|p| p.path != report.path)
            || self.current().version() != report.version
            || self.ime.is_some()
            || self.dialog.is_some()
            || self.palette.is_some()
        {
            return;
        }
        self.blank();
        let path = self.pane().path.clone();
        let d = self.docs.get_mut(&path).unwrap();
        d.analysis = Analysis::Plain;
        d.buffer = Buffer::new(Rope::from_str(&report.body));
        d.lines = d.buffer.text().len_lines();
        d.suggestion = Some(if report.redact {
            "redacted.jsonl"
        } else {
            "summary.txt"
        });
        d.buffer.recovered();
        d.changed = Some(Instant::now());
        d.last_input = d.changed;
        let generation = d.generation;
        self.pane_mut().mode = Mode::Source;
        self.draft_timer(path, generation, cx);
        self.message = self
            .tr(if report.redact {
                "Text and identifiers removed · save a new copy"
            } else {
                "Summary · save a new copy"
            })
            .to_owned();
        tracing::info!(redacted = report.redact, "trace analysis ready");
    }
    pub(crate) fn compare_trace(&mut self, cx: &mut Context<Self>) {
        let Some(other) = self
            .docs
            .iter()
            .filter(|(p, d)| **p != self.pane().path && d.timeline().is_some())
            .max_by_key(|(_, d)| d.last_shown)
            .map(|(_, d)| d.version())
        else {
            self.message = "Open another trajectory first".into();
            return;
        };
        self.palette(Kind::TraceDiff(self.current().version(), other), cx)
    }
    pub(crate) fn trace_diff(&mut self, second: Version, id: u64, query: String) {
        let Some((path, right)) = self.docs.iter().find(|(_, d)| d.version() == second) else {
            return;
        };
        let a = self.current().doc.clone();
        let b = right.doc.clone();
        let other = path.clone();
        self.search = Cancel::default();
        let stop = self.search.clone();
        if !self.jobs.submit(false, move |tx| {
            let (Some(x), Some(y)) = (a.snapshot(), b.snapshot()) else {
                return;
            };
            let (Model::Timeline(left), Model::Timeline(right)) = (&x.model, &y.model) else {
                return;
            };
            let found = differences((left, &x.source), (right, &y.source), other, &query, &stop);
            if !stop.stopped() {
                let _ = tx.send_blocking(Event::Hits(id, found, true));
            }
        }) {
            self.add_hits(id, vec![], true)
        }
    }
    pub(crate) fn choose_comparison(
        &mut self,
        a: Version,
        b: Version,
        hit: Hit,
        cx: &mut Context<Self>,
    ) {
        self.dismiss();
        if self.panes.is_empty()
            || self.current().version() != a
            || self
                .docs
                .get(&hit.path)
                .is_none_or(|d| d.version() != b || d.timeline().is_none())
        {
            self.message = "Document changed".into();
            return;
        }
        let left = self.active;
        if hit.line > 0 {
            self.trace_row(hit.line - 1)
        }
        self.switch(hit.path, None, true, true);
        self.pane_mut().mode = Mode::Live;
        if hit.score > 0 {
            self.trace_row(hit.score as usize - 1)
        }
        if hit.line > 0 {
            self.active = left
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn filters_reports_and_redaction_use_only_explicit_fields() {
        let input = r#"{"role":"user","content":"secret","timestamp":"2026-01-01T00:00:00Z"}
{"role":"assistant","content":"private","timestamp":"2026-01-01T00:00:01Z","usage":{"input_tokens":25,"output_tokens":17}}
"#;
        let text = Rope::from_str(input);
        let schema = &BUILTINS.0["turns"];
        let t = Timeline::parse(&text, Format::JsonLines, schema, &|| false).unwrap();
        let query = Condition::parse("role:assistant turn:1 error:no private");
        assert_eq!(query.text, "private");
        assert!(!query.matches(&t.events[0], ""));
        assert!(query.matches(&t.events[1], ""));
        let s = summary(&t, &text, false, false, &Cancel::default()).unwrap();
        assert!(
            s.contains("1000 ms") && s.contains("Input sum  25") && s.contains("Output sum  17")
        );
        let r = summary(&t, &text, true, false, &Cancel::default()).unwrap();
        assert!(!r.contains("secret") && !r.contains("private") && !r.contains("timestamp"));
        assert!(r.lines().all(|s| serde_json::from_str::<Value>(s).is_ok()));
        let other = Rope::from_str(&input.replace("private", "new"));
        let h = differences(
            (&t, &text),
            (
                &Timeline::parse(&other, Format::JsonLines, schema, &|| false).unwrap(),
                &other,
            ),
            "a".into(),
            "",
            &Cancel::default(),
        );
        assert_eq!(h.len(), 1);
        assert_eq!((h[0].line, h[0].score), (2, 2));
    }
}
