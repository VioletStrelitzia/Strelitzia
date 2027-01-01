//! Source-backed document projections.
pub mod archive;
pub mod book;
mod cjk;
pub mod code;
pub mod data;
mod incremental;
mod input;
use input::Input;
#[cfg(all(feature = "md-native", feature = "md-reference"))]
compile_error!(
    "Select exactly one Markdown engine. Use --no-default-features when trying md-native."
);
#[cfg(not(any(feature = "md-native", feature = "md-reference")))]
compile_error!("Select md-reference or md-native.");
mod markdown;
#[cfg(feature = "md-native")]
mod windowed;
#[cfg(feature = "md-native")]
pub use windowed::{WindowStats, window_limit};
mod math;
pub use violet_markdown::{Fallback, ParseDelta, ParseStats};
pub mod notes;
mod progressive;
mod projection;
pub use progressive::Stage;
pub mod sheets;
mod source_lines;
pub use math::{
    FormulaMetrics, FormulaStyle, InlineMetrics, RenderedFormula, formula, render_formula,
};
pub use projection::{OBJECT_ANCHOR, Part, Projection};
mod syntax;
pub use incremental::{MarkdownUpdate, Rows};
mod table;
pub mod writing;
use std::{borrow::Cow, collections::BTreeMap, ops::Range, sync::Arc};
pub use syntax::{declarations, supported};
pub use table::{Alignment, Table};
use violet_core::{Change, Rope, line_range};
#[cfg(feature = "md-reference")]
pub use violet_markdown::reference::events;
use violet_markdown::{CodeBlockKind, Event, Tag, TagEnd};
#[cfg(all(feature = "md-native", not(feature = "md-reference")))]
pub use violet_markdown_native::events;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Source,
    Live,
    Reading,
}
impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Source => "Source",
            Self::Live => "Live",
            Self::Reading => "Reading",
        }
    }
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Ink {
    #[default]
    Normal,
    Strong,
    Italic,
    Strike,
    Link,
    ListMarker,
    Code,
    Object,
    Muted,
    Keyword,
    Literal,
    Number,
    Function,
    Type,
    Comment,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub range: Range<usize>,
    pub ink: Ink,
}
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Media {
    Formula(String, bool),
    Image(String),
    BookImage { key: u64, index: u32 },
    Diagram(std::sync::Arc<str>),
}
pub const DIAGRAM_LIMIT: usize = 16 << 10;
pub const LONG_LINE_BYTES: usize = 16 << 10;
pub const LINE_WINDOW_CHARS: usize = 4096;
pub const DIAGRAM_PIXELS: u32 = 2 << 20;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub outer: Range<usize>,
    pub inner: Range<usize>,
    pub ink: Ink,
    pub link: Option<std::sync::Arc<str>>,
    pub media: Option<Media>,
}
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Row {
    pub heading: u8,
    pub quote: bool,
    pub code: bool,
    pub fence: bool,
    pub table: Option<std::sync::Arc<Table>>,
    pub header: bool,
    pub separator: bool,
    pub rule: bool,
    pub group: Option<Range<usize>>,
    pub marks: Vec<Mark>,
}

// A local paragraph edit preserves fence lines, but not absolute byte offsets.
#[derive(Debug, PartialEq, Clone)]
struct FenceHighlights {
    lines: Range<usize>,
    spans: Arc<[Span]>,
    offset: usize, // relative to the first byte of the fence
}

#[derive(Default)]
pub struct Document {
    pub data: Option<Box<Result<data::Snapshot, data::Issue>>>,
    json: Option<Box<data::JsonSource>>,
    pub rows: Rows,
    md: Option<Box<markdown::State>>,
    /// Exclusive end of the certified prefix for a partial first paint.
    trusted_until: Option<usize>,
    pub outline: Arc<Vec<(usize, String)>>,
    pub folds: Arc<BTreeMap<usize, usize>>,
    /// Absolute highlights for standalone source files.
    pub colors: Vec<Span>,
    fences: Arc<Vec<FenceHighlights>>,
    deferred: Option<Arc<Vec<progressive::Deferred>>>,
    syntax: Option<syntax::Syntax>,
    diagrams: Arc<BTreeMap<usize, (usize, Media)>>,
}

impl Document {
    /// Eviction weight, not allocator usage. Avoid traversing every mark or syntax node.
    pub fn cache_weight(&self, source_bytes: usize) -> usize {
        let syntax = if self.syntax.is_some() {
            source_bytes * 6
        } else {
            0
        };
        source_bytes
            + syntax
            + self
                .json
                .as_deref()
                .map_or(0, data::JsonSource::storage_bytes)
            + self.snapshot().map_or(0, |s| s.model.storage_bytes())
            + self.rows.storage_bytes()
            + self.region_cost()
            + self.blocks().map_or(0, |b| b.storage_bytes())
            + self.colors.capacity() * size_of::<Span>()
            + self.deferred_weight()
            + self.fences.capacity() * size_of::<FenceHighlights>()
            + self
                .fences
                .iter()
                .map(|f| f.spans.len() * size_of::<Span>())
                .sum::<usize>()
            + self.folds.len() * 32
            + self.outline.capacity() * size_of::<(usize, String)>()
            + self
                .outline
                .iter()
                .map(|(_, label)| label.capacity())
                .sum::<usize>()
    }
}

// Map a new row back to the last parsed snapshot. Only changed rows need raw text.
#[derive(Default, Clone)]
pub struct Pending {
    edits: Vec<(Range<usize>, isize, isize)>,
    // Byte counts shared by every snapshot since the last successful parse.
    unchanged: Option<(usize, usize)>,
    fallback: bool,
    batch: Option<Box<[Change]>>,
}
impl Pending {
    pub fn is_empty(&self) -> bool {
        !self.fallback && self.edits.is_empty()
    }
    /// Only a single dirty line guarantees unchanged line identities on both sides.
    pub fn single_line(&self) -> Option<usize> {
        match self.edits.as_slice() {
            [(range, 0, _)] if !self.fallback && range.len() == 1 => Some(range.start),
            _ => None,
        }
    }
    /// Every edit in this batch preserves line identities. A projection of
    /// any unlisted, ungrouped row may keep its visual layout and shift its offsets.
    pub fn dirty_rows(&self) -> Option<impl Iterator<Item = usize> + '_> {
        (!self.fallback
            && !self.edits.is_empty()
            && self
                .edits
                .iter()
                .all(|(range, lines, _)| *lines == 0 && range.len() == 1))
        .then(|| self.edits.iter().map(|(range, _, _)| range.start))
    }
    pub fn record(&mut self, text: &Rope, previous_lines: usize, changes: &[Change]) {
        if self.fallback || changes.len() != 1 {
            self.batch =
                (!self.fallback && self.edits.is_empty() && (2..=64).contains(&changes.len()))
                    .then(|| changes.to_vec().into_boxed_slice());
            self.fallback = true;
            self.unchanged = None;
            return;
        }
        let change = &changes[0];
        let end = change.range.start + change.inserted;
        let (prefix, suffix) = self.unchanged.unwrap_or((usize::MAX, usize::MAX));
        self.unchanged = Some((
            prefix.min(change.range.start),
            suffix.min(text.len_bytes() - end),
        ));
        let dirty = text.byte_to_line(change.range.start)..text.byte_to_line(end) + 1;
        let lines = text.len_lines() as isize - previous_lines as isize;
        let bytes = change.inserted as isize - change.range.len() as isize;
        // Rapid typing in one paragraph only needs one offset adjustment.
        if lines == 0
            && dirty.len() == 1
            && let Some((last, 0, shift)) = self.edits.last_mut()
            && *last == dirty
        {
            *shift += bytes;
        } else if self.edits.len() < 64 {
            self.edits.push((dirty, lines, bytes));
        } else {
            self.fallback = true;
            self.unchanged = None;
        }
    }
    fn map(&self, line: usize) -> Option<(usize, isize)> {
        if self.fallback {
            return None;
        }
        let mut n = line;
        let mut shift = 0;
        for (dirty, lines, bytes) in self.edits.iter().rev() {
            if dirty.contains(&n) {
                return None;
            }
            if n >= dirty.end {
                n = n.saturating_add_signed(-lines);
                shift += bytes;
            }
        }
        Some((n, shift))
    }
}
fn shifted(r: &Range<usize>, delta: isize) -> Range<usize> {
    r.start.saturating_add_signed(delta)..r.end.saturating_add_signed(delta)
}

fn mark(range: Range<usize>, inner: Range<usize>, ink: Ink) -> Mark {
    Mark {
        outer: range,
        inner,
        ink,
        link: None,
        media: None,
    }
}
impl Document {
    pub fn mermaid(text: &Rope) -> Self {
        let mut doc = Self::default();
        if text.len_bytes() > DIAGRAM_LIMIT || text.len_lines() > 193 {
            return doc;
        }
        let raw: Cow<'_, str> = text.slice(..).into();
        let source = raw.trim();
        if !source.is_empty() && raw.lines().count() <= 192 {
            Arc::make_mut(&mut doc.diagrams)
                .insert(0, (text.len_lines() - 1, Media::Diagram(source.into())));
        }
        doc
    }

    pub fn diagram_start(&self, line: usize, pending: &Pending) -> Option<(Range<usize>, &Media)> {
        if self.diagrams.is_empty() || !self.diagrams.contains_key(&pending.map(line)?.0) {
            return None;
        }
        self.diagram(line, pending)
    }
    // A changed fence or body must never be hidden behind a stale preview.
    pub fn diagram(&self, line: usize, pending: &Pending) -> Option<(Range<usize>, &Media)> {
        let (old, _) = pending.map(line)?;
        let (&first, (last, media)) = self.diagrams.range(..=old).next_back()?;
        if old > *last {
            return None;
        }
        let start = line.checked_sub(old - first)?;
        let end = start + (last - first) + 1;
        if !pending.edits.is_empty()
            && (start..end)
                .enumerate()
                .any(|(i, n)| pending.map(n).map(|v| v.0) != Some(first + i))
        {
            return None;
        }
        Some((start..end, media))
    }
    pub fn grouped(&self, line: usize, pending: &Pending) -> bool {
        pending
            .map(line)
            .and_then(|(n, _)| self.rows.block(&n))
            .is_some_and(|r| r.group.is_some())
    }
    pub fn markdown(rope: &Rope, cancelled: impl Fn() -> bool) -> Self {
        #[cfg(feature = "md-native")]
        if window_limit(rope.len_bytes()) {
            return Self::default().markdown_windows(
                rope,
                &Pending::default(),
                &[0..64],
                &cancelled,
                |_| {},
            );
        }
        Self::full_markdown(rope, cancelled)
    }
    fn full_markdown(rope: &Rope, cancelled: impl Fn() -> bool) -> Self {
        Self::parse_document(
            rope,
            &cancelled,
            progressive::Progress {
                visible: 0..0,
                emit: None,
                sent: false,
                jobs: vec![],
                #[cfg(feature = "md-native")]
                references: None,
            },
        )
    }
    // hygiene: allow-long(reason="One ordered stream assigns Markdown source ranges, container nesting and progress snapshots together.")
    // One large event consumer for all callers. A distinct monomorphization
    // per cancellation closure costs much more than a periodic indirect poll.
    #[inline(never)]
    fn parse_document(
        rope: &Rope,
        cancelled: &dyn Fn() -> bool,
        mut progress: progressive::Progress<'_>,
    ) -> Self {
        let source = Input::for_document(rope, &progress);
        let mut d = Self::default();
        let mut cjk = cjk::Strong::default();
        let mut inline = incremental::InlineRow::default();
        let mut index = markdown::Indexer::default();
        let mut stats = ParseStats {
            parsed_bytes: source.len(),
            ..Default::default()
        };
        let mut depth = 0usize;
        let frontier = rope.line_to_byte(progress.visible.end.min(rope.len_lines()));
        #[cfg(feature = "md-native")]
        let (stream, definitions, physical) =
            violet_markdown_native::document_events(rope, cancelled, source.refs.clone());
        #[cfg(feature = "md-native")]
        {
            index.cursor.physical = physical;
        }
        #[cfg(not(feature = "md-native"))]
        let stream = source.events(cancelled);
        for (i, (mut ev, mut range)) in stream.enumerate() {
            if i % 256 == 0 && cancelled() {
                return Self::default();
            }
            let top = depth == 0;
            if top
                && !progress.sent
                && progress.emit.is_some()
                && range.start > 0
                && range.start >= frontier
            {
                d.trusted_until = Some(rope.byte_to_line(range.start));
                progress.publish(&d, Stage::Visible);
                d.trusted_until = None;
            }
            index.see(rope, &source, &ev, &range, top);
            let mut recovered = false;
            match ev {
                Event::Start(ref tag) => {
                    if (top
                        && matches!(tag, Tag::Paragraph | Tag::Heading { .. } | Tag::BlockQuote))
                        || (depth == 1 && matches!(tag, Tag::TableRow | Tag::Item))
                    {
                        inline.begin(&mut index.cursor, &source, range.clone(), depth);
                    }
                    depth += 1;
                }
                Event::End(end) => {
                    depth -= 1;
                    cjk.leave(depth);
                    if inline.closes(depth) {
                        inline.commit(&mut d.rows, &source, end);
                        continue;
                    }
                    if depth != 0 && end == TagEnd::Paragraph {
                        if depth == 1 && !inline.closes(0) {
                            d.rows.finish_quoted_text(&source, &mut index.cursor, range);
                        }
                        continue;
                    }
                }
                Event::SoftBreak | Event::HardBreak => {
                    cjk = cjk::Strong::default();
                    continue;
                }
                Event::Text(_) => {
                    if range.len() != 1 || source.byte(range.start) != b'*' {
                        continue;
                    }
                    let Some(outer) = cjk.star(&source, &range, depth) else {
                        continue;
                    };
                    // The original events already accounted for nesting. Only
                    // the source interval is added to the projection.
                    ev = Event::Start(Tag::Strong);
                    range = outer;
                    recovered = true;
                }
                _ => {}
            }
            // Text, soft breaks and most container events never create rows.
            // Keep nesting accounting above this filter.
            if !matches!(
                ev,
                Event::Start(
                    Tag::Heading { .. }
                        | Tag::CodeBlock(_)
                        | Tag::BlockQuote
                        | Tag::Table(_)
                        | Tag::Strong
                        | Tag::Emphasis
                        | Tag::Strikethrough
                        | Tag::Link { .. }
                        | Tag::Image { .. }
                ) | Event::End(TagEnd::Paragraph | TagEnd::TableRow)
                    | Event::Code(_)
                    | Event::InlineMath(_)
                    | Event::DisplayMath(_)
                    | Event::Rule
            ) {
                continue;
            }
            if range.is_empty() {
                continue;
            }
            let r = source.trimmed(range);
            if r.is_empty() {
                continue;
            }
            let (line, base, next) = index.cursor.at(rope, &source, r.start);
            let last = if r.end <= next {
                line
            } else {
                rope.byte_to_line(r.end - 1)
            };
            let lines = line..last + 1;
            // Table, quote and fence ranges can span the entire file.
            // Never materialize one just to inspect the opening delimiter.
            let token = match ev {
                Event::Start(Tag::Heading { .. }) => source.slice(r.clone()),
                Event::End(TagEnd::Paragraph)
                | Event::Start(
                    Tag::Strong
                    | Tag::Emphasis
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. },
                )
                | Event::Code(_)
                    if lines.len() == 1 && r.len() <= LONG_LINE_BYTES =>
                {
                    source.slice(r.clone())
                }
                Event::Start(Tag::CodeBlock(_)) => {
                    source.slice(r.start..line_range(rope, line).end.max(r.start).min(r.end))
                }
                _ => Cow::Borrowed(""),
            };
            let raw = token.as_ref();
            match ev {
                Event::End(TagEnd::Paragraph)
                    if lines.len() == 1
                        && Rows::independent_paragraph(d.rows.block(&line), raw, r.start) =>
                {
                    d.rows.finish_paragraph(line, base);
                }
                Event::End(TagEnd::TableRow) if lines.len() == 1 => {
                    d.rows.finish_table_row(line, base)
                }
                Event::Start(Tag::Heading { level, .. }) => {
                    let body = raw.trim_start_matches('#').trim_start();
                    let start = r.end - body.len();
                    let row = inline.row(&mut d.rows, line);
                    row.heading = level;
                    row.marks.reserve_exact(1);
                    row.marks.push(mark(r.clone(), start..r.end, Ink::Strong));
                    Arc::make_mut(&mut d.outline)
                        .push((line, body.trim_end_matches('#').trim_end().to_owned()));
                }
                Event::Start(Tag::CodeBlock(kind)) => {
                    let fenced = matches!(kind, CodeBlockKind::Fenced(_));
                    let last = lines.end - 1;
                    if last > line + 1 {
                        Arc::make_mut(&mut d.folds).insert(line, last);
                    }
                    for n in lines.clone() {
                        let row = inline.row(&mut d.rows, n);
                        row.code = true;
                        row.group = Some(r.clone());
                        row.fence = fenced
                            && (n == line
                                || (n == last && {
                                    let end = line_range(rope, n);
                                    let start = row
                                        .marks
                                        .first()
                                        .map_or(end.start, |mark| mark.inner.start);
                                    source
                                        .slice(start..end.end)
                                        .trim_start()
                                        .starts_with(['`', '~'])
                                }));
                    }
                    if let CodeBlockKind::Fenced(lang) = kind
                        && last > line + 1
                        && r.len() < 131072
                    {
                        let content = rope.line_to_byte(line + 1)..rope.line_to_byte(last);
                        let language = lang.split_whitespace().next().unwrap_or("");
                        if (language.eq_ignore_ascii_case("mermaid")
                            || language.eq_ignore_ascii_case("mmd"))
                            && content.len() <= DIAGRAM_LIMIT
                            && last - line <= 193
                            && !d.rows.block(&line).is_some_and(|r| r.quote)
                        {
                            let opener = raw.trim_start().chars().next().unwrap_or('`');
                            let width = raw
                                .trim_start()
                                .chars()
                                .take_while(|&c| c == opener)
                                .count();
                            let raw_end = source.slice(line_range(rope, last));
                            let close = raw_end.trim();
                            if width >= 3
                                && close.len() >= width
                                && close.chars().all(|c| c == opener)
                            {
                                Arc::make_mut(&mut d.diagrams).insert(
                                    line,
                                    (last, Media::Diagram(source.slice(content).trim().into())),
                                );
                            }
                            continue;
                        }
                        if syntax::supported(language) {
                            progress.jobs.push(progressive::FenceJob {
                                lines: line + 1..last,
                                language: language.into(),
                                offset: content.start - r.start,
                                content,
                            });
                        }
                    }
                }
                Event::Start(Tag::BlockQuote) => {
                    for n in lines {
                        let row = inline.row(&mut d.rows, n);
                        row.quote = true;
                        let lr = if n == line {
                            source.trimmed(base..next)
                        } else {
                            line_range(rope, n)
                        };
                        let s = source.slice(lr.clone());
                        if let Some(i) = s.find('>') {
                            let tail = s[i + 1..].trim_start();
                            row.marks.reserve_exact(1);
                            row.marks.push(mark(
                                lr.clone(),
                                lr.end - tail.len()..lr.end,
                                Ink::Normal,
                            ));
                        }
                    }
                }
                Event::Start(Tag::Table(align)) if (1..=128).contains(&align.len()) => {
                    let table = std::sync::Arc::new(Table {
                        align,
                        lines: lines.clone(),
                    });
                    if !d.rows.begin_table(table, top, &cancelled) {
                        return Self::default();
                    }
                }
                Event::Rule => inline.row(&mut d.rows, line).rule = true,
                Event::Start(Tag::Strong | Tag::Emphasis | Tag::Strikethrough)
                | Event::Code(_)
                | Event::Start(Tag::Link { .. } | Tag::Image { .. })
                    if lines.len() == 1 =>
                {
                    let (cut, ink) = match ev {
                        Event::Start(Tag::Strong) => (2, Ink::Strong),
                        Event::Start(Tag::Emphasis) => (1, Ink::Italic),
                        Event::Start(Tag::Strikethrough) => (2, Ink::Strike),
                        Event::Code(_) => (raw.bytes().take_while(|b| *b == 96).count(), Ink::Code),
                        _ => (1, Ink::Link),
                    };
                    if r.len() < 2 * cut
                        || !raw.is_char_boundary(cut)
                        || !raw.is_char_boundary(r.len() - cut)
                    {
                        continue;
                    }
                    let mut m = mark(r.clone(), r.start + cut..r.end - cut, ink);
                    match ev {
                        Event::Start(Tag::Link {
                            dest_url,
                            link_type,
                            ..
                        }) => {
                            if let violet_markdown::LinkType::WikiLink { has_pothole } = link_type {
                                let skip = if has_pothole {
                                    raw.find('|').map_or(2, |i| i + 1)
                                } else {
                                    2
                                };
                                if raw.len() < skip + 2 {
                                    continue;
                                }
                                m.inner = r.start + skip..r.end - 2;
                                m.link = Some(format!("\0wiki{dest_url}").into());
                            } else {
                                m.link = Some(dest_url.as_ref().into());
                                if let Some(at) = raw.find(']') {
                                    m.inner.end = r.start + at;
                                }
                            }
                        }
                        Event::Start(Tag::Image { dest_url, .. }) => {
                            m.media = Some(Media::Image(dest_url.to_string()));
                            m.inner = r.start..r.start;
                        }
                        _ => {}
                    }
                    let marks = &mut inline.row(&mut d.rows, line).marks;
                    if recovered
                        && marks
                            .last()
                            .is_some_and(|prior| prior.outer.start > r.start)
                    {
                        // Emit the outer style before nested links and code.
                        let at = marks.partition_point(|prior| prior.outer.start <= r.start);
                        marks.insert(at, m);
                    } else {
                        marks.push(m);
                    }
                }
                Event::InlineMath(ref s) | Event::DisplayMath(ref s) => {
                    let mut m = mark(r.clone(), r.start..r.start, Ink::Code);
                    m.media = Some(Media::Formula(
                        s.trim().into(),
                        matches!(ev, Event::DisplayMath(_)),
                    ));
                    inline.row(&mut d.rows, line).marks.push(m);
                    for n in line + 1..lines.end {
                        let row = inline.row(&mut d.rows, n);
                        row.group = Some(r.clone());
                        row.separator = true;
                    }
                }
                _ => {}
            }
        }
        if cancelled() {
            return Self::default();
        }
        #[cfg(feature = "md-native")]
        drop(index.cursor.physical.take());
        progress.highlight(&mut d, rope, &cancelled, &mut stats);
        d.rows.compact();
        let mut state = markdown::State::new(rope);
        state.blocks = index.finish(rope);
        #[cfg(feature = "md-native")]
        if source.refs.is_none() && definitions.storage_bytes() != 0 {
            state.defs = Some(definitions)
        }
        stats.invalidated_blocks = state.blocks.len();
        stats.rebuilt_pages = d.rows.page_count();
        state.stats = stats;
        d.md = Some(Box::new(state));
        for i in 0..d.outline.len() {
            let n = d.outline[i].0;
            let depth = d.rows.heading(n);
            let end = d.outline[i + 1..]
                .iter()
                .find(|(m, _)| d.rows.heading(*m) <= depth)
                .map(|(m, _)| m - 1)
                .unwrap_or(rope.len_lines() - 1);
            if n < end {
                Arc::make_mut(&mut d.folds).insert(n, end);
            }
        }
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagrams_require_closed_unchanged_fences() {
        let plain = Rope::from_str("\r\nflowchart LR\r\nA-->B\r\n");
        let standalone = Document::mermaid(&plain);
        assert_eq!(
            standalone.diagram_start(0, &Pending::default()),
            Some((0..4, &Media::Diagram("flowchart LR\r\nA-->B".into())))
        );
        assert!(
            Document::mermaid(&Rope::from_str(&"A-->B\n".repeat(193)))
                .diagrams
                .is_empty()
        );
        let mut t = Rope::from_str(
            "~~~mermaid\r\nflowchart LR\r\nA-->B\r\n~~~\r\n\n```mmd\npie\n\"x\":2\n",
        );
        let d = Document::markdown(&t, || false);
        let mut pending = Pending::default();
        assert_eq!(
            d.diagram(2, &pending),
            Some((0..4, &Media::Diagram("flowchart LR\r\nA-->B".into())))
        );
        assert!(d.diagram(5, &pending).is_none());
        let at = t.line_to_byte(2);
        t.insert(at, "C");
        pending.record(
            &t,
            t.len_lines(),
            &[Change {
                range: at..at,
                inserted: 1,
            }],
        );
        assert!(d.diagram(0, &pending).is_none());
    }
    #[test]
    fn native_tex() {
        for s in [
            r"\frac{x}{y}",
            r"\int_0^1 x^2\,dx",
            r"\begin{pmatrix}1 & 2 \\ 3 & 4\end{pmatrix}",
        ] {
            assert!(formula(s, true, 21., true).unwrap().starts_with(b"\x89PNG"))
        }
    }
}
