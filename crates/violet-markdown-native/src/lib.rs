//! Native Markdown parser for Strelitzia.
//! Events carry original UTF-8 byte offsets even in indented containers.
#![forbid(unsafe_code)]

use std::{borrow::Cow, ops::Range};
use violet_core::Rope;
use violet_markdown::{Alignment, CodeBlockKind, Event, LinkType, Spanned, Tag, TagEnd};

mod fold;
mod source;
mod unicode;
use source::{Line, Source};

mod block;
mod containers;
mod grid;
mod html;
mod inline;
mod links;

pub use links::Definitions;
pub mod atlas;
mod resume;
pub use resume::{Resume, restart};
use std::{collections::VecDeque, sync::Arc};

pub fn events(s: &str) -> impl Iterator<Item = Spanned<'_>> {
    Parser::new(Source::Str(s), &|| false)
}
/// Rope input is never flattened. A cancelled operation must discard its partial output.
pub fn rope_events<'a, 'c>(
    text: &'a Rope,
    stop: &'c dyn Fn() -> bool,
) -> impl Iterator<Item = Spanned<'a>> + use<'a, 'c> {
    Parser::new(Source::Rope(violet_markdown::Cursor::new(text)), stop)
}
/// Parse a certified region using only references from the same snapshot.
pub fn region_events<'a, 'c>(
    text: &'a Rope,
    stop: &'c dyn Fn() -> bool,
    refs: Option<Arc<Definitions>>,
) -> impl Iterator<Item = Spanned<'a>> + use<'a, 'c> {
    Parser::seed(Source::Rope(violet_markdown::Cursor::new(text)), stop, refs)
}
pub fn region_with_references<'a, 'c>(
    text: &'a Rope,
    stop: &'c dyn Fn() -> bool,
    refs: Option<Arc<Definitions>>,
) -> (
    impl Iterator<Item = Spanned<'a>> + use<'a, 'c>,
    Arc<Definitions>,
) {
    let stream = Parser::seed(Source::Rope(violet_markdown::Cursor::new(text)), stop, refs);
    let refs = stream.refs.clone();
    (stream, refs)
}

/// Physical line boundaries are collected once, before container prefixes
/// are stripped. Only share them with projections when the document's Rope
/// (which *also* counts Unicode line separators) agrees on the break count.
pub struct PhysicalLines(Arc<Vec<Line>>);
impl PhysicalLines {
    #[inline]
    pub fn at(&self, byte: usize, hint: usize) -> Option<(usize, usize, usize)> {
        let lines = self.0.as_slice();
        let mut i = hint;
        for _ in 0..4 {
            let Some(line) = lines.get(i) else { break };
            if byte < line.a as usize {
                break;
            }
            if byte < line.after as usize {
                return Some((i, line.a as usize, line.after as usize));
            }
            i += 1;
        }
        let i = lines.partition_point(|line| line.after as usize <= byte);
        let l = lines.get(i)?;
        Some((i, l.a as usize, l.after as usize))
    }
}

/// Also lend the projector the parser's existing physical line table.
/// The table is transient and is not part of a stored document snapshot.
pub fn document_events<'a, 'c>(
    text: &'a Rope,
    stop: &'c dyn Fn() -> bool,
    refs: Option<Arc<Definitions>>,
) -> (
    impl Iterator<Item = Spanned<'a>> + use<'a, 'c>,
    Arc<Definitions>,
    Option<PhysicalLines>,
) {
    let (stream, physical) = prepare_document(text, stop, refs);
    let refs = stream.refs.clone();
    (stream, refs, physical)
}

/// For the source-backed document projector only. May omit ordinary Text
/// whose bytes are already in the Rope. Never omit literal single-star
/// markers used for CJK recovery, line breaks or any structural event.
pub fn projection_events<'a, 'c>(
    text: &'a Rope,
    stop: &'c dyn Fn() -> bool,
    refs: Option<Arc<Definitions>>,
) -> (
    impl Iterator<Item = Spanned<'a>> + use<'a, 'c>,
    Arc<Definitions>,
    Option<PhysicalLines>,
) {
    let (mut stream, physical) = prepare_document(text, stop, refs);
    stream.projecting = true;
    let refs = stream.refs.clone();
    (stream, refs, physical)
}

fn prepare_document<'a, 'c>(
    text: &'a Rope,
    stop: &'c dyn Fn() -> bool,
    refs: Option<Arc<Definitions>>,
) -> (Parser<'a, 'c>, Option<PhysicalLines>) {
    let source = Source::Rope(violet_markdown::Cursor::new(text));
    let lines = Rows::from(source.lines(stop));
    // A trailing newline adds one empty Rope line, with no parser event.
    let extra = usize::from(lines.last().is_none_or(|l| l.after > l.z));
    let physical =
        (lines.len() + extra == text.len_lines()).then(|| PhysicalLines(lines.data.clone()));
    let stream = Parser::from_lines(source, stop, refs, lines);
    (stream, physical)
}
mod request;
pub use request::{scan, scan_checked};
// Jobs carry relative slices, so taking a subrange never moves following rows.
// The stack, including all nested quotes and list items, lives on the heap.
#[derive(Clone)]
struct Rows {
    data: Arc<Vec<Line>>,
    range: Range<usize>,
}
impl Rows {
    fn from(data: Vec<Line>) -> Self {
        let n = data.len();
        Self {
            data: Arc::new(data),
            range: 0..n,
        }
    }
    fn sub(&self, r: Range<usize>) -> Self {
        Self {
            data: self.data.clone(),
            range: self.range.start + r.start..self.range.start + r.end,
        }
    }
}
impl std::ops::Deref for Rows {
    type Target = [Line];
    fn deref(&self) -> &[Line] {
        &self.data[self.range.clone()]
    }
}

#[derive(Clone, Copy, Default)]
struct Scope {
    after_def: bool,
    tight: bool,
    task: Option<(bool, usize)>,
    depth: u16,
}
impl Scope {
    fn nested(self) -> Self {
        Self {
            depth: self.depth + 1,
            ..Default::default()
        }
    }
}
enum Action<'a> {
    Blocks(Rows, Scope),
    End(TagEnd, Range<usize>),
    Items(containers::Items),
    Table(Rows, usize, bool),
    Literal(Rows, usize, bool),
    Prose(Rows),
    Inline(Box<inline::Pending<'a>>),
}
struct Parser<'a, 'c> {
    source: Source<'a>,
    stop: &'c dyn Fn() -> bool,
    tasks: Vec<Action<'a>>,
    out: VecDeque<Spanned<'a>>,
    replay: Option<Box<inline::Spool<'a>>>,
    refs: Arc<Definitions>,
    scratch: inline::Scratch,
    list_scratch: containers::Scratch,
    collect: bool,
    projecting: bool,
    cancelled: bool,
}
impl<'a, 'c> Parser<'a, 'c> {
    fn new(source: Source<'a>, stop: &'c dyn Fn() -> bool) -> Self {
        Self::seed(source, stop, None)
    }
    fn seed(
        source: Source<'a>,
        stop: &'c dyn Fn() -> bool,
        global: Option<Arc<Definitions>>,
    ) -> Self {
        let lines = Rows::from(source.lines(stop));
        Self::from_lines(source, stop, global, lines)
    }
    fn from_lines(
        source: Source<'a>,
        stop: &'c dyn Fn() -> bool,
        global: Option<Arc<Definitions>>,
        lines: Rows,
    ) -> Self {
        let local = global.is_none();
        let mut parser = Self {
            source,
            stop,
            tasks: vec![],
            out: VecDeque::new(),
            replay: None,
            refs: global.unwrap_or_default(),
            scratch: Default::default(),
            list_scratch: Default::default(),
            collect: false,
            projecting: false,
            cancelled: false,
        };
        if lines.is_empty() {
            return parser;
        }
        if local && parser.source.possible_definitions(stop) {
            parser.collect = true;
            parser
                .tasks
                .push(Action::Blocks(lines.clone(), Scope::default()));
            while parser.next().is_some() {}
            parser.collect = false;
        }
        parser.tasks.push(Action::Blocks(lines, Scope::default()));
        parser
    }
    fn resume(&mut self, mut rows: Rows, n: usize, scope: Scope) {
        debug_assert!(n != 0);
        if rows.len() > n {
            rows.range.start += n;
            self.tasks.push(Action::Blocks(
                rows,
                Scope {
                    task: None,
                    after_def: false,
                    ..scope
                },
            ));
        }
    }
    #[inline]
    fn emit(&mut self, e: Event<'a>, r: Range<usize>) {
        if !self.collect {
            self.out.push_back((e, r))
        }
    }
    fn open(&mut self, tag: Tag<'a>, r: Range<usize>) {
        if !self.collect {
            self.tasks.push(Action::End(tag.end(), r.clone()));
            self.emit(Event::Start(tag), r);
        }
    }
    fn check(&mut self, n: usize) -> bool {
        if n & 63 == 0 && (self.stop)() {
            self.cancelled = true
        }
        self.cancelled
    }
    // Keep task dispatch (and its large container stack frame) off the hot
    // path. Most calls already have an event from the current inline batch.
    #[inline(never)]
    fn fill(&mut self) -> bool {
        while self.out.is_empty() && self.replay.is_none() {
            let Some(job) = self.tasks.pop() else {
                return false;
            };
            if self.check(0) {
                return false;
            }
            match job {
                Action::Blocks(lines, scope) => self.flow(lines, scope),
                Action::End(end, r) => self.emit(Event::End(end), r),
                Action::Items(list) => self.item(list),
                Action::Table(rows, cols, first) => self.grid_row(rows, cols, first),
                Action::Literal(rows, indent, html) => self.literal(rows, indent, html),
                Action::Prose(rows) => self.prose(rows),
                Action::Inline(part) => self.continue_inlines(part),
            }
            if self.cancelled {
                return false;
            }
        }
        true
    }
}
impl<'a> Iterator for Parser<'a, '_> {
    type Item = Spanned<'a>;
    #[inline(always)]
    fn next(&mut self) -> Option<Self::Item> {
        if self.cancelled {
            return None;
        }
        loop {
            if self.out.is_empty() {
                if self.replay.is_some() {
                    if let Some(item) = self.replay_one() {
                        return Some(item);
                    }
                    if self.cancelled {
                        return None;
                    }
                }
                if !self.fill() {
                    return None;
                }
                if self.out.is_empty() {
                    continue;
                }
            }
            // Emphasis and WikiLink resolution can leave empty slots.
            if !matches!(self.out.front(), Some((Event::Text(t), _)) if t.is_empty()) {
                return self.out.pop_front();
            }
            self.out.pop_front();
        }
    }
}
#[cfg(test)]
mod contracts;
