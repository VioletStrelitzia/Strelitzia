//! Source-backed conversations. The projection engine is shared with the
//! small native extension and has no GPUI, TeX or syntax grammar dependencies.
mod lines;
pub use lines::Progressive;
mod events;
pub use events::Events;
#[cfg(not(feature = "trajectory"))]
mod extension;
#[cfg(not(feature = "trajectory"))]
pub use extension::bundled_schemas;
#[cfg(feature = "trajectory")]
pub use violet_records::bundled_schemas;
#[cfg(feature = "trajectory")]
use violet_records::mapping;
pub use violet_records::{EDIT_LIMIT, Event, MAX_EVENTS, Part, Role, Schema, Span};
mod update;
use super::{Document, Format, Issue, JsonSource, Kind, Model, Tree};
use std::{borrow::Cow, collections::HashMap, ops::Range};
use violet_core::Rope;
const MAX_IDS: usize = 2 << 20;
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Timeline {
    schema: u64,
    pub events: Events,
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
        self.events.storage_bytes()
    }
    pub fn parse(
        t: &Rope,
        format: Format,
        schema: &Schema,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, Issue> {
        Self::scan(t, format, schema, cancelled)?.finish(t, cancelled)
    }

    fn scan(
        t: &Rope,
        format: Format,
        schema: &Schema,
        cancelled: &dyn Fn() -> bool,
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
            events: Events::with_capacity(capacity),
            ..Self::default()
        };
        let mut chunk = Chunk::default();
        #[cfg(not(feature = "trajectory"))]
        let mut mapper = extension::Mapper::new(schema)?;
        Tree::read_json(
            format,
            t,
            cancelled,
            &schema.records,
            Some(&mut |tree, streamed| {
                if cancelled() {
                    return Err(Issue::Cancelled);
                }
                let offset = tree.entries[streamed.unwrap_or(0)].range();
                let fragment = chunk.fragment(t, offset.clone());
                #[cfg(feature = "trajectory")]
                {
                    let read = |r: Range<usize>| t.get_byte_slice(r).map(|v| v.to_string());
                    let record = mapping::Record {
                        entries: &tree.entries,
                        read: &read,
                        lines: tree.format == Format::JsonLines,
                        offset: offset.start,
                        fragment,
                    };
                    let mut batch = mapping::Batch {
                        events: timeline.events.building(),
                        records: timeline.records,
                        turns: timeline.turns,
                    };
                    record.map(streamed, schema, &mut batch, cancelled)?;
                    timeline.records = batch.records;
                    timeline.turns = batch.turns;
                    Ok(())
                }
                #[cfg(not(feature = "trajectory"))]
                mapper.consume(
                    tree,
                    streamed,
                    t,
                    fragment.as_deref(),
                    &mut timeline,
                    cancelled,
                )
            }),
        )?;
        Ok(timeline)
    }
    fn finish(mut self, t: &Rope, cancelled: &dyn Fn() -> bool) -> Result<Self, Issue> {
        if self.events.is_empty() {
            return Err(Issue::Empty);
        }
        self.associate(t, cancelled)?;
        self.events.building().shrink_to_fit();
        Ok(self)
    }
    fn associate(&mut self, t: &Rope, cancelled: &dyn Fn() -> bool) -> Result<(), Issue> {
        let events = self.events.building();
        let mut pending: HashMap<Cow<'_, str>, Option<usize>> = HashMap::new();
        let mut allocated = 0;
        for i in 0..events.len() {
            if i % 512 == 0 && cancelled() {
                return Err(Issue::Cancelled);
            }
            let role = events[i].role;
            if role == Role::Call {
                self.calls += 1
            }
            if !matches!(role, Role::Call | Role::Result | Role::Error) {
                continue;
            }
            let Some(id) = events[i].link.read(t, 512).filter(|s| !s.is_empty()) else {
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
                events[i].pair = Some(call as u32);
                events[call].pair = Some(i as u32);
                if events[i].name.b == 0 {
                    events[i].name = events[call].name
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
        Self::trajectory_view(format, text, schema, previous, source_visible, &cancelled)
    }
    fn trajectory_view(
        format: Format,
        text: &Rope,
        schema: &Schema,
        previous: Option<(&Self, &super::Pending)>,
        source_visible: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Self {
        let mut doc = if source_visible && format != Format::JsonLines {
            JsonSource::scan(text, cancelled)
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
                    Timeline::update_line(snapshot, pending, text, schema, cancelled)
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
                    .map_or_else(|| Timeline::index(text, format, schema, cancelled), Ok)
                    .map(Model::Timeline),
            );
            if source_visible && format == Format::JsonLines && !cancelled() {
                if doc.snapshot().is_some() {
                    doc.json = Some(Box::new(JsonSource::lines(text)));
                } else {
                    // Incomplete input has no verified anchors.
                    let full = JsonSource::scan(text, cancelled);
                    doc.json = full.json;
                    doc.folds = full.folds;
                }
            }
        }
        doc
    }
}
