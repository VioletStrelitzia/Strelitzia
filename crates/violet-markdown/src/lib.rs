//! The workstation's Markdown boundary. Source ranges are always UTF-8 bytes.
#![forbid(unsafe_code)]
mod blocks;
mod cursor;
pub use blocks::{Block, BlockId, BlockIndex, BlockKind, Builder, Checkpoint, Dependencies};
pub use cursor::Cursor;
#[cfg(feature = "reference")]
pub mod reference;
use std::{borrow::Cow, ops::Range};
use violet_core::{DocumentVersion, Rope};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum Alignment {
    #[default]
    None,
    Left,
    Center,
    Right,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LinkType {
    Inline,
    Reference,
    Collapsed,
    Shortcut,
    Autolink,
    Email,
    WikiLink { has_pothole: bool },
}
#[derive(Clone, Debug, PartialEq)]
pub enum CodeBlockKind<'a> {
    Indented,
    Fenced(Cow<'a, str>),
}
#[derive(Clone, Debug, PartialEq)]
pub enum Tag<'a> {
    Paragraph,
    Heading {
        level: u8,
    },
    BlockQuote,
    CodeBlock(CodeBlockKind<'a>),
    HtmlBlock,
    List(Option<u64>),
    Item,
    FootnoteDefinition(Cow<'a, str>),
    Table(Vec<Alignment>),
    TableHead,
    TableRow,
    TableCell,
    Emphasis,
    Strong,
    Strikethrough,
    Link {
        link_type: LinkType,
        dest_url: Cow<'a, str>,
        title: Cow<'a, str>,
    },
    Image {
        link_type: LinkType,
        dest_url: Cow<'a, str>,
        title: Cow<'a, str>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagEnd {
    Paragraph,
    Heading(u8),
    BlockQuote,
    CodeBlock,
    HtmlBlock,
    List(bool),
    Item,
    FootnoteDefinition,
    Table,
    TableHead,
    TableRow,
    TableCell,
    Emphasis,
    Strong,
    Strikethrough,
    Link,
    Image,
}
impl Tag<'_> {
    pub fn end(&self) -> TagEnd {
        use TagEnd as E;
        match self {
            Self::Paragraph => E::Paragraph,
            Self::Heading { level } => E::Heading(*level),
            Self::BlockQuote => E::BlockQuote,
            Self::CodeBlock(_) => E::CodeBlock,
            Self::HtmlBlock => E::HtmlBlock,
            Self::List(n) => E::List(n.is_some()),
            Self::Item => E::Item,
            Self::FootnoteDefinition(_) => E::FootnoteDefinition,
            Self::Table(_) => E::Table,
            Self::TableHead => E::TableHead,
            Self::TableRow => E::TableRow,
            Self::TableCell => E::TableCell,
            Self::Emphasis => E::Emphasis,
            Self::Strong => E::Strong,
            Self::Strikethrough => E::Strikethrough,
            Self::Link { .. } => E::Link,
            Self::Image { .. } => E::Image,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum MarkdownEvent<'a> {
    Start(Tag<'a>),
    End(TagEnd),
    Text(Cow<'a, str>),
    Code(Cow<'a, str>),
    InlineMath(Cow<'a, str>),
    DisplayMath(Cow<'a, str>),
    Html(Cow<'a, str>),
    InlineHtml(Cow<'a, str>),
    FootnoteReference(Cow<'a, str>),
    SoftBreak,
    HardBreak,
    Rule,
    TaskListMarker(bool),
}
pub use MarkdownEvent as Event;
pub type Spanned<'a> = (MarkdownEvent<'a>, Range<usize>);
pub trait Consumer {
    /// All borrowed values expire when the consumer returns. False stops delivery.
    fn event(&mut self, event: MarkdownEvent<'_>, range: Range<usize>) -> bool;
}
impl<F> Consumer for F
where
    F: for<'a> FnMut(MarkdownEvent<'a>, Range<usize>) -> bool,
{
    fn event(&mut self, e: MarkdownEvent<'_>, r: Range<usize>) -> bool {
        self(e, r)
    }
}
#[derive(Clone)]
pub struct TextSnapshot {
    pub version: DocumentVersion,
    pub text: Rope,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fallback {
    #[default]
    None,
    Initial,
    Boundary,
    Dependencies,
    Structure,
    Budget,
    Batch,
    Cancelled,
    WindowLimit,
}
#[derive(Default, Clone, Copy, Debug)]
pub struct ParseStats {
    pub parsed_bytes: usize,
    pub invalidated_blocks: usize,
    pub rebuilt_pages: usize,
    pub reused_pages: usize,
    pub highlighted_bytes: usize,
    pub compacted_bytes: usize,
    pub fallback_reason: Fallback,
    pub cancelled_work: usize,
}
#[derive(Clone, Debug, Default)]
pub struct ParseDelta {
    pub previous: Range<usize>,
    pub changed: Range<usize>,
    pub inserted: usize,
    pub removed: usize,
    pub reused: usize,
    pub stats: ParseStats,
}
pub const LOCAL_BYTES: usize = 64 << 10;
pub const LOCAL_BLOCKS: usize = 64;
pub const LARGE_THRESHOLD: usize = 20 << 20;
pub const WINDOW_BUDGET: usize = 32 << 20;
pub const SCRATCH_BUDGET: usize = 16 << 20;
pub struct ParseRequest<'a> {
    pub snapshot: &'a TextSnapshot,
    pub changed: Range<usize>,
    pub visible: Range<usize>,
    pub ticket: u64,
    pub cancel: &'a dyn Fn() -> bool,
    pub scratch_limit: usize,
    pub derived_limit: usize,
}
