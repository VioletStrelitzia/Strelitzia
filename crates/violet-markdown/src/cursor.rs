//! Two adjacent leaves cover most forward reads, even when a block starts
//! near a leaf boundary. All borrows come from the original immutable input.
use std::{borrow::Cow, cell::Cell, ops::Range};
use violet_core::Rope;

type Leaf<'a> = (usize, &'a str);
pub struct Cursor<'a> {
    pub text: &'a Rope,
    recent: Cell<Leaf<'a>>,
    previous: Cell<Leaf<'a>>,
}
impl<'a> Cursor<'a> {
    pub fn new(text: &'a Rope) -> Self {
        Self {
            text,
            recent: Cell::new((0, "")),
            previous: Cell::new((0, "")),
        }
    }
    #[inline]
    fn locate(&self, at: usize) -> Leaf<'a> {
        let (start, s) = self.recent.get();
        if at.wrapping_sub(start) < s.len() {
            return (start, s);
        }
        self.lookup(at)
    }
    #[inline(never)]
    fn lookup(&self, at: usize) -> Leaf<'a> {
        let (start, s) = self.previous.get();
        if at.wrapping_sub(start) < s.len() {
            return (start, s);
        }
        let (s, base, ..) = self.text.chunk_at_byte(at);
        self.previous.set(self.recent.replace((base, s)));
        (base, s)
    }
    #[inline]
    pub fn byte(&self, offset: usize) -> u8 {
        let (base, text) = self.locate(offset);
        text.as_bytes()[offset - base]
    }
    #[inline]
    pub fn tail(&self, start: usize) -> &'a str {
        let (base, text) = self.locate(start);
        &text[start - base..]
    }
    #[inline]
    pub fn get(&self, r: Range<usize>) -> Cow<'a, str> {
        if r.is_empty() {
            return Cow::Borrowed("");
        }
        let head = self.tail(r.start);
        if r.len() <= head.len() {
            Cow::Borrowed(&head[..r.len()])
        } else {
            self.crossing(r, head)
        }
    }
    fn crossing(&self, r: Range<usize>, head: &str) -> Cow<'a, str> {
        let second = self.tail(r.start + head.len());
        let rest = r.len() - head.len();
        if rest > second.len() {
            return self.text.byte_slice(r).into();
        }
        let mut value = String::with_capacity(r.len());
        value.push_str(head);
        value.push_str(&second[..rest]);
        Cow::Owned(value)
    }
}

#[test]
fn adjacent_reads_match_contiguous_utf8_in_either_direction() {
    let s = "中👩🏻‍🔬word\n\n".repeat(400);
    let t = Rope::from_str(&s);
    let scan = Cursor::new(&t);
    for (p, _) in s
        .char_indices()
        .step_by(7)
        .chain(s.char_indices().rev().step_by(31))
    {
        for n in [0, 31, 998, 1200, 2203] {
            let end = s.floor_char_boundary(p + n);
            assert_eq!(scan.get(p..end), s[p..end]);
            if end > p {
                assert_eq!(scan.byte(end - 1), s.as_bytes()[end - 1])
            }
        }
    }
}
