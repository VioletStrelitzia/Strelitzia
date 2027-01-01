//! Byte-oriented, immutable input. A range wholly inside a leaf borrows it.
//! A crossing interval is copied only for the lifetime of the current token.
use super::*;
use memchr::memchr2_iter;
pub(crate) enum Source<'a> {
    Str(&'a str),
    Rope(violet_markdown::Cursor<'a>),
}
impl<'a> Source<'a> {
    pub fn get(&self, a: usize, b: usize) -> Cow<'a, str> {
        if a == b {
            return Cow::Borrowed("");
        }
        match self {
            Self::Str(s) => Cow::Borrowed(&s[a..b]),
            Self::Rope(s) => s.get(a..b),
        }
    }
    pub fn append(&self, out: &mut String, r: Range<usize>) {
        match self {
            Self::Str(s) => out.push_str(&s[r]),
            Self::Rope(c) => {
                let mut start = r.start;
                while start < r.end {
                    let leaf = c.tail(start);
                    let count = leaf.len().min(r.end - start);
                    out.push_str(&leaf[..count]);
                    start += count;
                }
            }
        }
    }

    #[inline]
    pub fn byte(&self, at: usize) -> u8 {
        match self {
            Self::Str(s) => s.as_bytes()[at],
            Self::Rope(cursor) => cursor.byte(at),
        }
    }
    fn chunks(&self) -> impl Iterator<Item = &'a str> {
        let (a, b) = match self {
            Self::Str(s) => (Some(*s), None),
            Self::Rope(s) => (None, Some(s.text.chunks())),
        };
        a.into_iter().chain(b.into_iter().flatten())
    }
    pub fn lines(&self, stop: &dyn Fn() -> bool) -> Vec<Line> {
        // Count LF in contiguous input with memchr's bulk counter. Sampling
        // undercounts on heterogeneous notes, which can double the vector.
        // CR-only files may still grow it. No capacity guess affects parsing.
        let hint = match self {
            Source::Rope(s) => s.text.len_lines(),
            Source::Str(s) => memchr::memchr_iter(b'\n', s.as_bytes()).count() + 1,
        };
        let mut lines = Vec::with_capacity(hint.min(65_536));
        let mut pos = 0;
        let mut a = 0;
        let mut checked = 0;
        let mut cr = false;
        for chunk in self.chunks() {
            for p in memchr2_iter(10, 13, chunk.as_bytes()) {
                let i = pos + p;
                if i >= checked {
                    if stop() {
                        return vec![];
                    }
                    checked = i + 8192;
                }
                if cr && a == i && chunk.as_bytes()[p] == 10 {
                    if let Some(last) = lines.last_mut() {
                        let last: &mut Line = last;
                        last.after += 1;
                    }
                } else {
                    lines.push(Line::new(a, i, i + 1));
                }
                a = i + 1;
                cr = chunk.as_bytes()[p] == 13;
            }
            pos += chunk.len();
            if pos >= checked {
                if stop() {
                    return vec![];
                }
                checked = pos + 8192;
            }
        }
        if pos > a {
            lines.push(Line::new(a, pos, pos));
        }
        lines
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    pub a: u32,
    pub z: u32,
    pub after: u32,
    pub pad: u16,
    pub column: u16,
}
pub fn indent(bytes: &[u8], start: usize) -> (usize, usize) {
    indent_of(bytes.iter().copied(), start)
}
fn indent_of(bytes: impl Iterator<Item = u8>, start: usize) -> (usize, usize) {
    let mut col = start;
    let mut n = 0;
    for b in bytes {
        match b {
            32 => col += 1,
            9 => col += 4 - col % 4,
            _ => break,
        }
        n += 1
    }
    (n, col - start)
}
impl Line {
    pub fn new(a: usize, b: usize, end: usize) -> Self {
        Self {
            a: a as u32,
            z: b as u32,
            after: end as u32,
            pad: 0,
            column: 0,
        }
    }
    pub fn raw<'a>(&self, src: &Source<'a>) -> Cow<'a, str> {
        src.get(self.a as usize, self.z as usize)
    }
    pub fn blank(&self, src: &Source<'_>) -> bool {
        self.a == self.z || (self.indented(src) && self.content(src).0.a == self.z)
    }
    fn indented(self, src: &Source<'_>) -> bool {
        if self.a >= self.z {
            return false;
        }
        let byte = src.byte(self.a as usize);
        matches!(byte, b' ' | b'\t')
    }
    pub fn trim(self, bytes: &[u8]) -> (Self, usize) {
        self.trim_bytes(bytes.iter().copied())
    }
    fn trim_bytes(self, bytes: impl Iterator<Item = u8>) -> (Self, usize) {
        let (n, cols) = indent_of(bytes, self.column as usize + self.pad as usize);
        let count = cols + self.pad as usize;
        let mut row = self;
        row.a += n as u32;
        row.pad = 0;
        row.column = row.column.wrapping_add(count as u16);
        (row, count)
    }
    pub fn advance(&mut self, n: usize) {
        self.a += n as u32;
        self.column = self.column.wrapping_add(n as u16);
    }
    pub fn dedent(mut self, src: &Source<'_>, mut amount: usize) -> Self {
        let take = amount.min(self.pad as usize);
        self.pad -= take as u16;
        self.column = self.column.wrapping_add(take as u16);
        amount -= take;
        while amount != 0 && self.a < self.z {
            let step = match src.byte(self.a as usize) {
                32 => 1,
                9 => 4 - self.column as usize % 4,
                _ => break,
            };
            self.a += 1;
            self.column = self.column.wrapping_add(amount.min(step) as u16);
            if step >= amount {
                self.pad = (step - amount) as u16;
                break;
            }
            amount -= step;
        }
        self
    }
}

impl Source<'_> {
    pub fn possible_definitions(&self, stop: &dyn Fn() -> bool) -> bool {
        let mut right = false;
        let mut count = 0;
        for s in self.chunks() {
            for segment in s.as_bytes().chunks(16_384) {
                if count & 15 == 0 && stop() {
                    return false;
                }
                count += 1;
                if right && segment.first() == Some(&b':')
                    || memchr::memmem::find(segment, b"]:").is_some()
                {
                    return true;
                }
                right = segment.last() == Some(&b']');
            }
        }
        false
    }
}
impl Line {
    pub fn content(self, src: &Source<'_>) -> (Self, usize) {
        if self.pad == 0 && !self.indented(src) {
            return (self, 0);
        }
        self.trim_bytes((self.a..self.z).map(|i| src.byte(i as usize)))
    }
    pub fn range(self) -> Range<usize> {
        self.a as usize..self.after as usize
    }
}
#[inline]
pub fn subset<'a>(s: &Cow<'a, str>, r: Range<usize>) -> Cow<'a, str> {
    match s {
        Cow::Borrowed(v) => Cow::Borrowed(&v[r]),
        Cow::Owned(v) => Cow::Owned(v[r].to_owned()),
    }
}
pub fn spaces(c: char) -> bool {
    matches!(c, ' ' | '\t')
}
impl Line {
    // The top bit does not change the column modulo four used for tabs.
    pub fn lazy(mut self) -> Self {
        self.column |= 0x8000;
        self
    }
    pub fn is_lazy(self) -> bool {
        self.column & 0x8000 != 0
    }
}

impl Line {
    pub fn carriage(self, src: &Source<'_>) -> bool {
        self.after == self.z + 1 && src.get(self.z as usize, self.after as usize) == "\r"
    }
}
