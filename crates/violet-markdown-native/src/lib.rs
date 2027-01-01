//! Independent Markdown parser for the Strelitzia trial engine.
//! Events carry original UTF-8 byte offsets even in indented containers.
#![forbid(unsafe_code)]

use std::{borrow::Cow, ops::Range};
use violet_core::Rope;
use violet_markdown::{Alignment, CodeBlockKind, Event, LinkType, Spanned, Tag, TagEnd};

mod source;
mod unicode;
use source::{Line, Source};

mod block;
mod containers;
mod grid;
mod html;
mod inline;
mod links;

use links::Definitions;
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
/// Deliver directly to a consumer. Returns false if either side stopped early.
pub fn scan(
    request: &violet_markdown::ParseRequest<'_>,
    out: &mut impl violet_markdown::Consumer,
) -> bool {
    for (e, r) in rope_events(&request.snapshot.text, request.cancel) {
        if !out.event(e, r) {
            return false;
        }
    }
    !(request.cancel)()
}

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
enum Action {
    Blocks(Rows, Scope),
    End(TagEnd, Range<usize>),
    Items(containers::Items),
    Table(Rows, usize, bool),
    Literal(Rows, usize, bool),
}
struct Parser<'a, 'c> {
    source: Source<'a>,
    stop: &'c dyn Fn() -> bool,
    tasks: Vec<Action>,
    out: VecDeque<Spanned<'a>>,
    refs: Definitions,
    scratch: inline::Scratch,
    collect: bool,
    cancelled: bool,
}
impl<'a, 'c> Parser<'a, 'c> {
    fn new(source: Source<'a>, stop: &'c dyn Fn() -> bool) -> Self {
        let lines = Rows::from(source.lines(stop));
        let mut parser = Self {
            source,
            stop,
            tasks: vec![],
            out: VecDeque::new(),
            refs: Definitions::default(),
            scratch: Default::default(),
            collect: false,
            cancelled: false,
        };
        if lines.is_empty() {
            return parser;
        }
        if parser.source.possible_definitions(stop) {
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
}
impl<'a> Iterator for Parser<'a, '_> {
    type Item = Spanned<'a>;
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.cancelled {
                return None;
            }
            if let Some(ev) = self.out.pop_front() {
                if matches!(ev.0,Event::Text(ref v) if v.is_empty()) {
                    continue;
                }
                return Some(ev);
            }
            let job = self.tasks.pop()?;
            if self.check(0) {
                return None;
            }
            match job {
                Action::Blocks(lines, scope) => self.flow(lines, scope),
                Action::End(end, r) => return Some((Event::End(end), r)),
                Action::Items(list) => self.item(list),
                Action::Table(rows, cols, first) => self.grid_row(rows, cols, first),
                Action::Literal(rows, indent, html) => self.literal(rows, indent, html),
            }
        }
    }
}
#[cfg(test)]
mod contracts;
