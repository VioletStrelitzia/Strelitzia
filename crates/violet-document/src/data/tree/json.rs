//! Stream JSON over Rope chunks. No owned strings, serde Value or retained
//! syntax tree. JSON Lines requires a physical break between complete values.
use super::{Entry, Format, Issue, Kind, MAX_DEPTH, MAX_NODES, NONE, Tree};
use violet_core::Rope;

type Result<T> = std::result::Result<T, Issue>;

type Visit<'a> = dyn FnMut(&Tree, Option<usize>) -> Result<()> + 'a;

#[inline]
fn plain_prefix(bytes: [u8; 8]) -> usize {
    // A borrow can mark a later lane too, never an earlier one. Only the
    // first set high bit matters, so process in little-endian byte order.
    const ONE: u64 = 0x0101_0101_0101_0101;
    let word = u64::from_le_bytes(bytes);
    let quote = word ^ (ONE * u64::from(b'"'));
    let slash = word ^ (ONE * u64::from(b'\\'));
    let flags = (word.wrapping_sub(ONE * 32) & !word)
        | (quote.wrapping_sub(ONE) & !quote)
        | (slash.wrapping_sub(ONE) & !slash);
    ((flags & (ONE * 128)).trailing_zeros() / 8) as usize
}

// Both Linux and Windows x86-64 guarantee SSE2. Only skip plain runs;
// escape and control handling remain in the same scalar JSON parser.
#[cfg(target_arch = "x86_64")]
#[inline]
fn long_prefix(s: &[u8]) -> usize {
    use std::arch::x86_64::*;
    let mut n = 0;
    // SAFETY: chunks_exact produces complete unaligned 16-byte blocks.
    unsafe {
        let control = _mm_set1_epi8(31);
        for block in s.as_chunks::<16>().0 {
            let a = _mm_loadu_si128(block.as_ptr().cast());
            let special = _mm_or_si128(
                _mm_cmpeq_epi8(a, _mm_set1_epi8(b'"' as i8)),
                _mm_cmpeq_epi8(a, _mm_set1_epi8(b'\\' as i8)),
            );
            let bits = _mm_movemask_epi8(_mm_or_si128(
                special,
                _mm_cmpeq_epi8(a, _mm_min_epu8(a, control)),
            ));
            if bits != 0 {
                return n + bits.trailing_zeros() as usize;
            }
            n += 16;
        }
    }
    n
}

#[cfg(target_arch = "x86_64")]
#[test]
fn vector_scan_stops_before_each_control_and_escape() {
    for i in 0..64 {
        for value in 0u8..=255 {
            let mut sample = [b'a'; 64];
            sample[i] = value;
            let expected = sample
                .iter()
                .position(|&c| c < 32 || c == b'"' || c == b'\\')
                .unwrap_or(64);
            assert_eq!(long_prefix(&sample), expected);
        }
    }
}

#[test]
fn scan_prefix_stops_on_the_same_byte_as_the_scalar_reader() {
    for lane in 0..8 {
        for next in 0..=u8::MAX {
            for first in 0..=u8::MAX {
                let mut bytes = [b'a'; 8];
                bytes[lane] = first;
                if lane < 7 {
                    bytes[lane + 1] = next;
                }
                let expected = bytes
                    .iter()
                    .position(|b| matches!(b, 0..=31 | b'"' | b'\\'));
                assert_eq!(plain_prefix(bytes), expected.unwrap_or(8));
            }
        }
    }
}

struct Reader<'a, 'v> {
    paths: &'a [String],
    visit: Option<&'v mut Visit<'v>>,
    streamed: bool,
    text: &'a Rope,
    chunks: violet_core::Chunks<'a>,
    rest: &'a [u8],
    at: usize,
    line: usize,
    cancelled: &'a dyn Fn() -> bool,
    tree: Tree,
}

impl Tree {
    pub(in crate::data) fn json(
        format: Format,
        text: &Rope,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self> {
        Self::read_json(format, text, cancelled, &[], None)
    }

    /// JSONL trajectories can contain millions of fields. Consume and clear
    /// one top-level value at a time, reusing the entry buffer across records.
    pub(in crate::data) fn read_json<'v>(
        format: Format,
        text: &Rope,
        cancelled: &impl Fn() -> bool,
        paths: &[String],
        visit: Option<&'v mut Visit<'v>>,
    ) -> Result<Self> {
        if text.len_bytes() > u32::MAX as usize {
            return Err(Issue::Limit);
        }
        let mut r = Reader {
            paths,
            visit,
            streamed: false,
            text,
            rest: &[],
            chunks: text.chunks(),
            at: 0,
            line: 0,
            cancelled,
            tree: Self {
                format,
                entries: Vec::new(),
            },
        };
        r.refill()?;
        r.whitespace()?;
        let mut ordinal = 0;
        while r.peek().is_some() {
            let line = r.line;
            r.value(0, NONE, NONE, ordinal)?;
            if format == Format::JsonLines && r.line != line {
                return Err(Issue::Invalid(r.at));
            }
            r.whitespace()?;
            if r.peek().is_some() && (format != Format::JsonLines || r.line == line) {
                return Err(Issue::Invalid(r.at));
            }
            if let Some(consume) = &mut r.visit {
                if !r.streamed {
                    consume(&r.tree, None)?;
                }
                r.streamed = false;
                r.tree.entries.clear();
            }
            ordinal += 1;
        }
        if ordinal == 0 {
            return Err(Issue::Empty);
        }
        r.tree.entries.shrink_to_fit();
        Ok(r.tree)
    }
}

impl Reader<'_, '_> {
    fn refill(&mut self) -> Result<()> {
        if (self.cancelled)() {
            return Err(Issue::Cancelled);
        }
        self.rest = self.chunks.next().unwrap_or_default().as_bytes();
        Ok(())
    }
    fn peek(&self) -> Option<u8> {
        self.rest.first().copied()
    }
    #[inline]
    fn bump(&mut self) -> Result<u8> {
        let (&b, rest) = self.rest.split_first().ok_or(Issue::Invalid(self.at))?;
        self.rest = rest;
        self.at += 1;
        self.line += usize::from(b == b'\n');
        if self.rest.is_empty() {
            self.refill()?;
        }
        Ok(b)
    }
    fn expect(&mut self, byte: u8) -> Result<()> {
        if self.peek() != Some(byte) {
            return Err(Issue::Invalid(self.at));
        }
        self.bump()?;
        Ok(())
    }
    fn whitespace(&mut self) -> Result<()> {
        loop {
            match self.peek() {
                Some(b' ' | b'\t' | b'\n' | b'\r') => {
                    self.bump()?;
                }
                Some(b'/') if self.tree.format == Format::JsonComments => {
                    self.bump()?;
                    match self.bump()? {
                        b'/' => {
                            while !matches!(self.peek(), None | Some(b'\r' | b'\n')) {
                                self.bump()?;
                            }
                        }
                        b'*' => loop {
                            if self.bump()? == b'*' && self.peek() == Some(b'/') {
                                self.bump()?;
                                break;
                            }
                        },
                        _ => return Err(Issue::Invalid(self.at - 1)),
                    }
                }
                _ => return Ok(()),
            }
        }
    }
    fn string(&mut self) -> Result<()> {
        self.expect(b'"')?;
        loop {
            // The rope already guarantees UTF-8. Skip runs that cannot end
            // the string, start an escape or contain an unescaped control.
            // Never cross a chunk here: refill also checks cancellation.
            #[cfg(target_arch = "x86_64")]
            if self.rest.len() >= 32 {
                let bytes = long_prefix(self.rest);
                self.at += bytes;
                self.rest = &self.rest[bytes..];
            }
            while let Some(bytes) = self.rest.first_chunk::<8>() {
                let n = plain_prefix(*bytes);
                self.rest = &self.rest[n..];
                self.at += n;
                if n != 8 {
                    break;
                }
            }
            if self.rest.is_empty() {
                self.refill()?;
            }
            match self.bump()? {
                b'"' => return Ok(()),
                b'\\' => match self.bump()? {
                    b'u' => {
                        for _ in 0..4 {
                            if !self.bump()?.is_ascii_hexdigit() {
                                return Err(Issue::Invalid(self.at - 1));
                            }
                        }
                    }
                    b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => {}
                    _ => return Err(Issue::Invalid(self.at - 1)),
                },
                0..=31 => return Err(Issue::Invalid(self.at - 1)),
                _ => {}
            }
        }
    }
    fn digits(&mut self) -> Result<()> {
        let start = self.at;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.bump()?;
        }
        if start == self.at {
            return Err(Issue::Invalid(self.at));
        }
        Ok(())
    }
    fn number(&mut self) -> Result<()> {
        if self.peek() == Some(b'-') {
            self.bump()?;
        }
        if self.peek() == Some(b'0') {
            self.bump()?;
        } else {
            self.digits()?;
        }
        if self.peek() == Some(b'.') {
            self.bump()?;
            self.digits()?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.bump()?;
            if matches!(self.peek(), Some(b'-' | b'+')) {
                self.bump()?;
            }
            self.digits()?;
        }
        Ok(())
    }
    fn value(&mut self, depth: u8, parent: u32, key_start: u32, key_end: u32) -> Result<()> {
        if depth > MAX_DEPTH || self.tree.entries.len() >= MAX_NODES {
            return Err(Issue::Limit);
        }
        let start = self.at as u32;
        let kind = match self.peek() {
            Some(b'{') => Kind::Map,
            Some(b'[') => Kind::List,
            Some(b'"') => {
                self.string()?;
                Kind::String
            }
            Some(b'-' | b'0'..=b'9') => {
                self.number()?;
                Kind::Number
            }
            Some(c @ (b't' | b'f' | b'n')) => {
                let word: &[u8] = match c {
                    b't' => b"true",
                    b'f' => b"false",
                    _ => b"null",
                };
                for &b in word {
                    self.expect(b)?;
                }
                if c == b'n' { Kind::Null } else { Kind::Boolean }
            }
            _ => return Err(Issue::Invalid(self.at)),
        };
        let index = self.tree.entries.len();
        self.tree.entries.push(Entry {
            start,
            key_start,
            key_end,
            kind,
            parent,
            depth,
            end: 0,
            next: 0,
            children: 0,
        });
        // Stream the top array or the first named record collection. If
        // several paths are configured, only the highest priority one can
        // be safely selected before the rest of the object has been read.
        let stream = kind == Kind::List
            && self.visit.is_some()
            && !self.streamed
            && match depth {
                0 => self.paths.iter().any(|k| k == "$"),
                1 if key_start != NONE => self.paths.first().is_some_and(|name| {
                    name != "$"
                        && !name.contains('.')
                        && self
                            .text
                            .byte_slice((key_start as usize + 1)..(key_end as usize - 1))
                            == name.as_str()
                }),
                _ => false,
            };
        if stream {
            self.streamed = true;
        }
        let mut children = 0;
        if kind.group() {
            self.bump()?;
            self.whitespace()?;
            let close = if kind == Kind::Map { b'}' } else { b']' };
            while self.peek() != Some(close) {
                if children > 0 {
                    self.expect(b',')?;
                    self.whitespace()?;
                    if self.tree.format == Format::JsonComments && self.peek() == Some(close) {
                        break;
                    }
                }
                let (key, end) = if kind == Kind::Map {
                    let key = self.at;
                    self.string()?;
                    let end = self.at;
                    self.whitespace()?;
                    self.expect(b':')?;
                    self.whitespace()?;
                    (key as u32, end as u32)
                } else {
                    (NONE, children)
                };
                let child_index = self.tree.entries.len();
                self.value(depth + 1, index as u32, key, end)?;
                if stream && let Some(visit) = &mut self.visit {
                    visit(&self.tree, Some(child_index))?;
                    self.tree.entries.truncate(child_index);
                }
                children += 1;
                self.whitespace()?;
            }
            self.expect(close)?;
        }
        let next = self.tree.entries.len() as u32;
        let entry = &mut self.tree.entries[index];
        entry.end = self.at as u32;
        entry.next = next;
        entry.children = children;
        Ok(())
    }
}
