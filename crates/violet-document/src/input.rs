//! Borrow the Rope and request only the bytes used by the consumer.
use super::*;
use violet_markdown::Spanned;

pub(super) struct Input<'t> {
    pub rope: &'t Rope,
    cursor: violet_markdown::Cursor<'t>,
    pub refs: Option<Arc<violet_markdown_native::Definitions>>,
}
impl<'t> Input<'t> {
    pub fn for_document(rope: &'t Rope, progress: &progressive::Progress<'_>) -> Self {
        Self {
            refs: progress.references.clone(),
            ..Self::new(rope)
        }
    }
    pub fn new(rope: &'t Rope) -> Self {
        Self {
            rope,
            cursor: violet_markdown::Cursor::new(rope),
            refs: None,
        }
    }
    pub fn events<'a>(&'a self, stop: &'a dyn Fn() -> bool) -> impl Iterator<Item = Spanned<'a>> {
        violet_markdown_native::region_events(self.rope, stop, self.refs.clone())
    }
    pub fn len(&self) -> usize {
        self.rope.len_bytes()
    }
    pub fn byte(&self, offset: usize) -> u8 {
        self.cursor.byte(offset)
    }
    pub fn tail(&self, start: usize) -> &str {
        self.cursor.tail(start)
    }
    pub fn slice(&self, r: Range<usize>) -> Cow<'_, str> {
        self.cursor.get(r)
    }
    pub fn trimmed(&self, mut r: Range<usize>) -> Range<usize> {
        while r.end > r.start && matches!(self.byte(r.end - 1), b'\n' | b'\r') {
            r.end -= 1
        }
        r
    }
    pub fn char_at(&self, at: usize) -> Option<char> {
        self.tail(at).chars().next()
    }
    pub fn previous(&self, at: usize) -> Option<char> {
        if at == 0 {
            return None;
        }
        let mut p = at - 1;
        while p > 0 && self.byte(p) & 0xc0 == 0x80 {
            p -= 1
        }
        self.char_at(p)
    }
}
