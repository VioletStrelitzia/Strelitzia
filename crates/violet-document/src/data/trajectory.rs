//! Source-backed agent conversations. Store spans, not copies of an entire
//! transcript or a serde DOM. Tool payloads are inert text.
mod lines;
mod schema;
mod update;
use super::{Document, Format, Issue, JsonSource, Kind, Model, Tree};
pub use schema::{Part, Schema};
use serde::Deserialize;
use std::{borrow::Cow, collections::HashMap, ops::Range};
use violet_core::Rope;

pub const EDIT_LIMIT: usize = 256 << 10;
const MAX_EVENTS: usize = 131_072;
const MAX_IDS: usize = 2 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
    Reasoning,
    Call,
    Result,
    Error,
    Event,
}
impl Role {
    fn known(s: &str) -> Option<Self> {
        Some(match s {
            "system" | "developer" | "instruction" => Self::System,
            "user" | "human" | "user_message" | "prompt" => Self::User,
            "assistant" | "agent" | "model" | "ai" | "gpt" | "agent_message" => Self::Assistant,
            "thinking" | "reasoning" | "agent_reasoning" | "reasoning_text" | "summary_text" => {
                Self::Reasoning
            }
            "call" | "tool_call" | "tool_use" | "function_call" | "custom_tool_call"
            | "server_tool_use" => Self::Call,
            "tool"
            | "function"
            | "result"
            | "tool_result"
            | "observation"
            | "function_call_output"
            | "custom_tool_call_output" => Self::Result,
            "error" | "failure" => Self::Error,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Span {
    a: u32,
    b: u32,
}

impl Span {
    fn range(self) -> Range<usize> {
        self.a as usize..self.b as usize
    }
    fn read<'a>(self, text: &'a Rope, max: usize) -> Option<Cow<'a, str>> {
        if self.b == 0 || self.range().len() > max {
            return None;
        }
        let raw = Cow::from(text.get_byte_slice(self.range())?);
        if !raw.starts_with('"') {
            return Some(raw);
        }
        if let Cow::Borrowed(s) = raw
            && !s.contains('\\')
        {
            return serde_json::from_str::<&str>(s).ok().map(Cow::Borrowed);
        }
        serde_json::from_str::<String>(&raw).ok().map(Cow::Owned)
    }
    fn label(self, text: &Rope, max: usize) -> Option<String> {
        self.read(text, max).map(Cow::into_owned)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub role: Role,
    pub turn: u32,
    pub record: u32,
    pub pair: Option<u32>,
    pub kind: Kind,
    start: u32,
    body: Span,
    name: Span,
    link: Span,
    time: Span,
    single_line: bool,
    fallback: bool,
}

impl Event {
    pub fn range(&self) -> Range<usize> {
        self.body.range()
    }
    pub fn name(&self, t: &Rope) -> Option<String> {
        self.name.label(t, 512)
    }
    pub fn id(&self, t: &Rope) -> Option<String> {
        self.link.label(t, 512)
    }
    pub fn time(&self, t: &Rope) -> Option<String> {
        self.time.label(t, 128)
    }

    pub fn preview(&self, t: &Rope, count: usize) -> String {
        self.excerpt(t, count, false)
    }

    /// A detail preview preserves the tool's line breaks. It must not
    /// materialise multi-megabyte image data just to show the first page.
    pub fn detail_preview(&self, t: &Rope) -> String {
        self.excerpt(t, 4096, true)
    }

    /// Up to 12 ASCII bytes may need removing when a prefix ends within a
    /// surrogate escape. The result is only for display, never for editing.
    fn excerpt(&self, t: &Rope, count: usize, multiline: bool) -> String {
        let raw = t.byte_slice(self.range());
        let limit = count.saturating_mul(2).saturating_add(12);
        let truncated = raw.len_chars() > limit;
        let head: Cow<'_, str> = if truncated { raw.slice(..limit) } else { raw }.into();
        let value = if self.kind == Kind::String {
            if !truncated {
                if let Some(s) = head.strip_prefix('"').and_then(|v| v.strip_suffix('"'))
                    && !s.contains('\\')
                {
                    return Self::clip(s, count, multiline, false);
                }
                serde_json::from_str::<String>(&head)
                    .map(Cow::Owned)
                    .unwrap_or(head)
            } else {
                let mut head = head.into_owned();
                let mut decoded = None;
                for _ in 0..=12 {
                    head.push('"');
                    decoded = serde_json::from_str::<String>(&head).ok();
                    if decoded.is_some() {
                        break;
                    }
                    head.pop();
                    head.pop();
                }
                Cow::Owned(decoded.unwrap_or(head))
            }
        } else {
            head
        };
        Self::clip(&value, count, multiline, truncated)
    }
    fn clip(value: &str, count: usize, multiline: bool, truncated: bool) -> String {
        let mut s = String::with_capacity(value.len().min(count.saturating_mul(3)));
        let mut chars = value.chars();
        for c in chars.by_ref().take(count) {
            s.push(
                if c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t')) {
                    ' '
                } else {
                    c
                },
            );
        }
        if multiline
            && truncated
            && let Some(at) = s.find(";base64,")
        {
            s.truncate(at + ";base64,".len());
        }
        if truncated || !chars.as_str().is_empty() {
            s.push('…')
        }
        s
    }
    pub fn value(&self, t: &Rope) -> Option<String> {
        let raw: Cow<'_, str> = t.get_byte_slice(self.range())?.into();
        if self.kind == Kind::String {
            serde_json::from_str(&raw).ok()
        } else {
            Some(raw.into_owned())
        }
    }
    pub fn editable(&self, t: &Rope) -> Option<String> {
        if self.fallback || self.range().len() > EDIT_LIMIT {
            return None;
        }
        self.value(t)
    }
    pub fn replacement(&self, t: &Rope, input: &str) -> Option<String> {
        if input.len() > EDIT_LIMIT {
            return None;
        }
        if self.editable(t)? == input {
            return Some(t.byte_slice(self.range()).to_string());
        }
        let new = match self.kind {
            Kind::String => serde_json::to_string(input).ok()?,
            Kind::List | Kind::Map => {
                if self.single_line && input.contains(['\n', '\r']) {
                    return None;
                }
                let open = if self.kind == Kind::List { '[' } else { '{' };
                if !input.trim_start().starts_with(open) {
                    return None;
                }
                serde_json::from_str::<serde::de::IgnoredAny>(input).ok()?;
                input.to_owned()
            }
            _ => return None,
        };
        (new.len() <= EDIT_LIMIT).then_some(new)
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Timeline {
    schema: u64,
    pub events: Vec<Event>,
    pub turns: u32,
    pub records: u32,
    pub calls: usize,
    pub pairs: usize,
}

impl Timeline {
    /// Start source colouring at a known JSON token boundary. In a long
    /// string only the run of backslashes just before the viewport can
    /// affect its initial escape state.
    pub(super) fn source_anchor(&self, at: usize) -> (usize, bool) {
        let e = &self.events[self.locate(at)];
        let r = e.range();
        if r.end <= at {
            (r.end, false)
        } else if r.start < at {
            (r.start, e.kind == Kind::String)
        } else if r.start == at {
            (at, false)
        } else {
            ((e.start as usize).min(at), false)
        }
    }

    pub fn locate(&self, byte: usize) -> usize {
        let i = self.events.partition_point(|e| e.body.a as usize <= byte);
        if let Some(item) = self.events.get(i)
            && item.start as usize <= byte
            && (i == 0 || item.record != self.events[i - 1].record)
        {
            return i;
        }
        i.saturating_sub(1)
    }
    pub fn storage_bytes(&self) -> usize {
        self.events.capacity() * size_of::<Event>()
    }
    pub fn parse(
        t: &Rope,
        format: Format,
        schema: &Schema,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, Issue> {
        Self::scan(t, format, schema, cancelled)?.finish(t, cancelled)
    }

    fn scan(
        t: &Rope,
        format: Format,
        schema: &Schema,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, Issue> {
        // A common JSONL record contributes one event. Bound the initial
        // allocation for sparse, malformed or whitespace-heavy inputs.
        let capacity = if format == Format::JsonLines && t.len_lines() >= 1024 {
            t.len_lines().min(t.len_bytes() / 32).min(16_384)
        } else {
            0
        };
        let mut timeline = Self {
            schema: schema.identity(),
            events: Vec::with_capacity(capacity),
            ..Self::default()
        };
        let mut chunk = Chunk::default();
        Tree::read_json(
            format,
            t,
            cancelled,
            &schema.records,
            Some(&mut |tree, streamed| {
                if cancelled() {
                    return Err(Issue::Cancelled);
                }
                let record = Record::new(tree, t, streamed.unwrap_or(0), &mut chunk);
                if let Some(row) = streamed {
                    return record.append(row, schema, &mut timeline);
                }
                let Some(container) = schema.records.iter().find_map(|p| {
                    record
                        .select(0, p)
                        .filter(|&i| p == "$" || tree.entries[i].kind == Kind::List)
                }) else {
                    return Err(Issue::Invalid(tree.entries[0].range().start));
                };
                for row in record.list(container) {
                    if cancelled() {
                        return Err(Issue::Cancelled);
                    }
                    if row == 0 {
                        record.append(row, schema, &mut timeline)?
                    } else {
                        Record::new(tree, t, row, &mut chunk).append(row, schema, &mut timeline)?
                    }
                }
                Ok(())
            }),
        )?;
        Ok(timeline)
    }
    fn finish(mut self, t: &Rope, cancelled: &impl Fn() -> bool) -> Result<Self, Issue> {
        if self.events.is_empty() {
            return Err(Issue::Empty);
        }
        self.associate(t, cancelled)?;
        self.events.shrink_to_fit();
        Ok(self)
    }
    fn associate(&mut self, t: &Rope, cancelled: &impl Fn() -> bool) -> Result<(), Issue> {
        let mut pending: HashMap<Cow<'_, str>, Option<usize>> = HashMap::new();
        let mut allocated = 0;
        for i in 0..self.events.len() {
            if i % 512 == 0 && cancelled() {
                return Err(Issue::Cancelled);
            }
            let role = self.events[i].role;
            if role == Role::Call {
                self.calls += 1
            }
            if !matches!(role, Role::Call | Role::Result | Role::Error) {
                continue;
            }
            let Some(id) = self.events[i].link.read(t, 512).filter(|s| !s.is_empty()) else {
                continue;
            };
            if role == Role::Call {
                // Repeated outstanding IDs are ambiguous. Do not guess a match.
                if let Some(slot) = pending.get_mut(&id) {
                    *slot = None;
                } else if allocated + id.len() <= MAX_IDS {
                    allocated += id.len();
                    pending.insert(id, Some(i));
                }
            } else if let Some(call) = pending.remove(&id) {
                // Ambiguous outstanding IDs own space too, even though no
                // event can be linked when the result is finally received.
                allocated -= id.len();
                let Some(call) = call else { continue };
                self.events[i].pair = Some(call as u32);
                self.events[call].pair = Some(i as u32);
                if self.events[i].name.b == 0 {
                    self.events[i].name = self.events[call].name
                }
                self.pairs += 1;
            }
        }
        Ok(())
    }
}

/// Neighbouring records commonly reside in the same rope leaf. The cache
/// borrows one leaf only for the duration of this scan, never across edits.
#[derive(Default)]
struct Chunk<'a> {
    bytes: &'a str,
    offset: usize,
}

impl<'a> Chunk<'a> {
    fn fragment(&mut self, text: &'a Rope, range: Range<usize>) -> Option<Cow<'a, str>> {
        if range.len() > 16 << 10 {
            return None;
        }
        if range.start < self.offset || range.start >= self.offset + self.bytes.len() {
            (self.bytes, self.offset, ..) = text.chunk_at_byte(range.start);
        }
        if range.end <= self.offset + self.bytes.len() {
            let local = range.start - self.offset..range.end - self.offset;
            return Some(Cow::Borrowed(&self.bytes[local]));
        }
        Some(text.byte_slice(range).into())
    }
}

/// Path selection runs against validated node boundaries. A field name is
/// matched as a complete JSON key, never by substring search in message text.
struct Record<'a> {
    tree: &'a Tree,
    text: &'a Rope,
    lines: bool,
    offset: usize,
    fragment: Option<Cow<'a, str>>,
}
impl<'a> Record<'a> {
    // Most records fit into one rope chunk. For a split small record, copy
    // it just once instead of walking the rope for every field selector.
    fn new<'t: 'a>(tree: &'a Tree, text: &'t Rope, row: usize, chunk: &mut Chunk<'t>) -> Self {
        let r = tree.entries[row].range();
        let offset = r.start;
        Self {
            tree,
            text,
            lines: tree.format == Format::JsonLines,
            offset,
            fragment: chunk.fragment(text, r),
        }
    }
    fn local(&self, r: Range<usize>) -> Option<&str> {
        self.fragment
            .as_ref()?
            .get(r.start.checked_sub(self.offset)?..r.end.checked_sub(self.offset)?)
    }
    fn nodes(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.tree.entries[index].next as usize;
        let mut i = index + 1;
        std::iter::from_fn(move || {
            if i >= end {
                return None;
            }
            let n = i;
            i = self.tree.entries[i].next as usize;
            Some(n)
        })
    }
    fn list(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let array = self.tree.entries[index].kind == Kind::List;
        (!array)
            .then_some(index)
            .into_iter()
            .chain(self.nodes(index).take(if array { usize::MAX } else { 0 }))
    }
    fn select(&self, mut node: usize, path: &str) -> Option<usize> {
        if path == "$" {
            return Some(node);
        }
        for key in path.split('.') {
            node = self.nodes(node).find(|&i| {
                let Some(r) = self.tree.entries[i].key() else {
                    return false;
                };
                if let Some(raw) = self.local(r.clone()) {
                    return &raw[1..raw.len() - 1] == key
                        || (raw.len() <= 512
                            && raw.contains('\\')
                            && serde_json::from_str::<String>(raw).is_ok_and(|s| s == key));
                }
                if r.len() == key.len() + 2 && self.text.byte_slice(r.start + 1..r.end - 1) == key {
                    return true;
                }
                if r.len() > 512 || r.len() < key.len() + 2 {
                    return false;
                }
                let v = self.text.byte_slice(r);
                v.bytes().any(|c| c == b'\\')
                    && serde_json::from_str::<String>(&v.to_string()).is_ok_and(|s| s == key)
            })?
        }
        Some(node)
    }
    fn first(&self, node: usize, paths: &[String]) -> Option<usize> {
        paths
            .iter()
            .filter_map(|p| self.select(node, p))
            .find(|&i| self.tree.entries[i].kind != Kind::Null)
    }
    fn span(&self, index: Option<usize>) -> Span {
        let Some(i) = index else {
            return Span::default();
        };
        let r = self.tree.entries[i].range();
        Span {
            a: r.start as u32,
            b: r.end as u32,
        }
    }
    fn role(&self, node: usize, fields: &[String], schema: &Schema) -> Option<Role> {
        fields.iter().find_map(|path| {
            let span = self.span(self.select(node, path));
            if let Some(raw) = self.local(span.range())
                && raw.len() >= 2
                && !raw.contains('\\')
            {
                return schema.classify(raw.trim_matches('"'));
            }
            schema.classify(&span.label(self.text, 128)?)
        })
    }
    fn matches(&self, row: usize, path: &str, values: &[String]) -> bool {
        let Some(index) = self.select(row, path) else {
            return false;
        };
        let span = self.span(Some(index));
        if span.range().len() > 128 {
            return false;
        }
        if let Some(raw) = self.local(span.range())
            && !raw.contains('\\')
        {
            // The JSON parser already checked both quotes and all control
            // characters. Unescaped conditions require no further decoding.
            let label = raw
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(raw);
            return values.iter().any(|v| v == label);
        }
        span.read(self.text, 128)
            .is_some_and(|s| values.iter().any(|v| v == &*s))
    }
    fn append(&self, row: usize, schema: &Schema, timeline: &mut Timeline) -> Result<(), Issue> {
        let base = timeline.events.len();
        let role = self.role(row, &schema.role, schema).unwrap_or(Role::Event);
        let time = self.span(self.first(row, &schema.time));
        let parent_name = self.first(row, &schema.name);
        let parent_id = self.first(row, &schema.link);
        let start = self.tree.entries[row].range().start as u32;
        timeline.records += 1;
        for part in &schema.parts {
            if let Some(when) = &part.when
                && !self.matches(row, when, &part.values)
            {
                continue;
            }
            let Some(block) = self.select(row, &part.path) else {
                continue;
            };
            let before = timeline.events.len();
            for item in self.list(block) {
                let tail_role = if part.tail_roles.is_empty() {
                    None
                } else {
                    let role = self.role(item, &part.role, schema);
                    if !role.is_some_and(|r| part.tail_roles.contains(&r)) {
                        timeline.events.truncate(before);
                        continue;
                    }
                    role
                };
                let Some(body) = self.first(item, &part.body) else {
                    continue;
                };
                let kind = self.tree.entries[body].kind;
                if !matches!(kind, Kind::String | Kind::Map | Kind::List)
                    || (part.skip_empty
                        && kind == Kind::String
                        && self.tree.entries[body].range().len() == 2)
                {
                    continue;
                }
                if timeline.events.len() >= MAX_EVENTS {
                    return Err(Issue::Limit);
                }
                let role = part
                    .kind
                    .or(tail_role)
                    .or_else(|| self.role(item, &part.role, schema))
                    .unwrap_or(role);
                timeline.events.push(Event {
                    role,
                    kind,
                    record: timeline.records,
                    turn: 0,
                    pair: None,
                    start,
                    time,
                    body: self.span(Some(body)),
                    name: self.span(self.first(item, &part.name).or(parent_name)),
                    link: self.span(self.first(item, &part.link).or(parent_id)),
                    single_line: self.lines,
                    fallback: false,
                });
            }
            if part.stop && timeline.events.len() > before {
                break;
            }
        }
        if timeline.events.len() == base {
            if base >= MAX_EVENTS {
                return Err(Issue::Limit);
            }
            timeline.events.push(Event {
                role,
                kind: self.tree.entries[row].kind,
                record: timeline.records,
                turn: 0,
                pair: None,
                start,
                time,
                body: self.span(Some(row)),
                name: self.span(parent_name),
                link: self.span(parent_id),
                single_line: self.lines,
                fallback: true,
            });
        }
        // A custom schema can list parts in any order. Lookup and edit
        // anchors always follow original byte order, with one event per span.
        timeline.events[base..].sort_by_key(|e| e.body.a);
        let mut next = base;
        for i in base..timeline.events.len() {
            if next > base && timeline.events[i].body.a < timeline.events[next - 1].body.b {
                continue;
            }
            timeline.events.swap(i, next);
            next += 1;
        }
        timeline.events.truncate(next);
        if timeline.events[base..].iter().any(|e| e.role == Role::User) {
            timeline.turns += 1;
        }
        for e in &mut timeline.events[base..] {
            e.turn = timeline.turns;
        }
        Ok(())
    }
}

impl Document {
    pub fn needs_trace_source(&self) -> bool {
        self.data.is_some() && self.json.is_none()
    }

    pub fn for_trajectory(
        format: Format,
        text: &Rope,
        schema: &Schema,
        previous: Option<(&Self, &super::Pending)>,
        source_visible: bool,
        cancelled: impl Fn() -> bool + Sync,
    ) -> Self {
        let mut doc = if source_visible && format != Format::JsonLines {
            JsonSource::scan(text, &cancelled)
        } else {
            Self::default()
        };
        if !cancelled() {
            let incremental = previous.and_then(|(doc, pending)| {
                let snapshot = doc.snapshot()?;
                if !matches!(&snapshot.model,Model::Timeline(t) if t.schema==schema.identity()) {
                    return None;
                }
                if format == Format::JsonLines {
                    Timeline::update_line(snapshot, pending, text, schema, &cancelled)
                } else if text.is_instance(&snapshot.source)
                    && let Model::Timeline(t) = &snapshot.model
                {
                    Some(t.clone())
                } else {
                    None
                }
            });
            doc.set_data(
                text,
                incremental
                    .map_or_else(|| Timeline::index(text, format, schema, &cancelled), Ok)
                    .map(Model::Timeline),
            );
            if source_visible && format == Format::JsonLines && !cancelled() {
                if doc.snapshot().is_some() {
                    doc.json = Some(Box::new(JsonSource::lines(text)));
                } else {
                    // Incomplete input has no verified anchors.
                    let full = JsonSource::scan(text, &cancelled);
                    doc.json = full.json;
                    doc.folds = full.folds;
                }
            }
        }
        doc
    }
}
