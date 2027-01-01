//! Keep the reference engine's contiguous input and the native cursor
//! behind one read-only interface. Only request bytes used by the consumer.
use super::*;
use violet_markdown::Spanned;

pub(super) struct Input<'t> {
    pub rope: &'t Rope,
    #[cfg(feature = "md-native")]
    cursor: violet_markdown::Cursor<'t>,
    #[cfg(feature = "md-native")]
    pub refs: Option<Arc<violet_markdown_native::Definitions>>,
    #[cfg(feature = "md-reference")]
    text: Cow<'t, str>,
}
impl<'t> Input<'t> {
    pub fn for_document(rope: &'t Rope, _progress: &progressive::Progress<'_>) -> Self {
        #[cfg(feature = "md-native")]
        {
            Self {
                refs: _progress.references.clone(),
                ..Self::new(rope)
            }
        }
        #[cfg(not(feature = "md-native"))]
        {
            Self::new(rope)
        }
    }
    pub fn new(rope: &'t Rope) -> Self {
        Self {
            rope,
            #[cfg(feature = "md-native")]
            cursor: violet_markdown::Cursor::new(rope),
            #[cfg(feature = "md-native")]
            refs: None,
            #[cfg(feature = "md-reference")]
            text: rope.slice(..).into(),
        }
    }
    #[cfg(feature = "md-reference")]
    pub fn events<'a>(&'a self, _: &'a dyn Fn() -> bool) -> impl Iterator<Item = Spanned<'a>> {
        events(&self.text)
    }
    #[cfg(all(feature = "md-native", not(feature = "md-reference")))]
    pub fn events<'a>(&'a self, stop: &'a dyn Fn() -> bool) -> impl Iterator<Item = Spanned<'a>> {
        violet_markdown_native::region_events(self.rope, stop, self.refs.clone())
    }
    pub fn len(&self) -> usize {
        self.rope.len_bytes()
    }
    pub fn byte(&self, offset: usize) -> u8 {
        #[cfg(feature = "md-reference")]
        {
            self.text.as_bytes()[offset]
        }
        #[cfg(not(feature = "md-reference"))]
        {
            self.cursor.byte(offset)
        }
    }
    pub fn tail(&self, start: usize) -> &str {
        #[cfg(feature = "md-reference")]
        {
            &self.text[start..]
        }
        #[cfg(not(feature = "md-reference"))]
        {
            self.cursor.tail(start)
        }
    }
    pub fn slice(&self, r: Range<usize>) -> Cow<'_, str> {
        #[cfg(feature = "md-reference")]
        {
            Cow::Borrowed(&self.text[r])
        }
        #[cfg(not(feature = "md-reference"))]
        {
            self.cursor.get(r)
        }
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
