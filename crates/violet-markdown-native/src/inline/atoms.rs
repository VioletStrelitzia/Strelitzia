//! Verbatim spans shield their contents from emphasis and links.
use super::*;
use memchr::memchr;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Ticks {
    missing: BTreeSet<usize>,
}
impl<'a> Inline<'a, '_> {
    pub(super) fn code(&mut self, at: usize) -> usize {
        let s = self.text.value.as_ref();
        let b = s.as_bytes();
        let width = b[at..].iter().take_while(|&&c| c == b'`').count();
        let start = at + width;
        if !self.ticks.missing.contains(&width) {
            let mut i = start;
            while let Some(n) = memchr(b'`', &b[i..]) {
                i += n;
                let count = b[i..].iter().take_while(|&&c| c == b'`').count();
                if count == width {
                    let end = i + width;
                    let mut value = self.text.part(start..i);
                    if value.contains(['\r', '\n']) {
                        value = Cow::Owned(value.replace(['\r', '\n'], " "))
                    }

                    if value.starts_with(' ')
                        && value.ends_with(' ')
                        && value.bytes().any(|v| v != b' ')
                    {
                        value = source::subset(&value, 1..value.len() - 1);
                    }
                    self.emit(Event::Code(value), at..end);
                    return end;
                }
                i += count
            }
            self.ticks.missing.insert(width);
        }
        self.plain(at, start);
        start
    }
    pub(super) fn math(&mut self, at: usize) -> Option<usize> {
        let b = self.text.value.as_bytes();
        let display = b.get(at + 1) == Some(&b'$');
        let width = if display { 2 } else { 1 };
        let a = at + width;
        if !display && b.get(a)?.is_ascii_whitespace() {
            return None;
        }
        let scan = self.math_scope.get_or_insert_with(|| MathScope {
            cursor: at,
            ..Default::default()
        });
        scan.advance(b, at);
        let goal = scan.key();
        let mut depth = *scan;
        let mut i = a;
        while let Some(&c) = b.get(i) {
            if (i - a) & 8191 == 8191 && (self.stop)() {
                return None;
            }
            match c {
                b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => i += 1,
                b'{' | b'}' => depth.brace(c),
                b'$' if depth.key() == goal => {
                    if (display && b.get(i + 1) != Some(&b'$'))
                        || (!display && b[i - 1].is_ascii_whitespace())
                    {
                        return None;
                    }
                    let end = i + width;
                    let t = self.text.part(a..i);

                    self.emit(
                        if display {
                            Event::DisplayMath(t)
                        } else {
                            Event::InlineMath(t)
                        },
                        at..end,
                    );
                    return Some(end);
                }
                _ => (),
            }
            i += 1
        }
        None
    }
    pub(super) fn angle(&mut self, a: usize) -> Option<usize> {
        let t = &self.text.value[a..];
        if let Some((n, link_type)) = html::autolink(t) {
            let z = a + n;
            let value = self.text.part(a + 1..z - 1);
            self.emit(
                Event::Start(Tag::Link {
                    link_type,
                    dest_url: value.clone(),
                    title: Cow::Borrowed(""),
                }),
                a..z,
            );
            self.emit(Event::Text(value), a + 1..z - 1);
            self.emit(Event::End(TagEnd::Link), a..z);
            return Some(z);
        }
        let z = a + html::inline(t)?;
        self.emit(Event::InlineHtml(self.text.part(a..z)), a..z);
        Some(z)
    }
}

// The dialect distinguishes sibling TeX groups, not just their depth. Keep
// identities for the first 24 parents. Beyond that only nesting is compared.
// Compact identities are cyclic (the 256th group shares the root's ID).
#[derive(Clone, Copy, Default)]
pub(super) struct MathScope {
    cursor: usize,
    depth: usize,
    serial: u8,
    path: [u8; 25],
}
impl MathScope {
    fn key(self) -> usize {
        if self.depth < self.path.len() {
            self.path[self.depth] as usize
        } else {
            256 + self.depth
        }
    }
    fn brace(&mut self, b: u8) {
        match b {
            b'{' => {
                self.depth += 1;
                self.serial = self.serial.wrapping_add(1);
                if let Some(id) = self.path.get_mut(self.depth) {
                    *id = self.serial
                }
            }
            b'}' if self.depth != 0 => self.depth -= 1,
            b'}' => {
                self.serial = self.serial.wrapping_add(1);
                self.path[0] = self.serial
            }
            _ => (),
        }
    }
    fn advance(&mut self, b: &[u8], end: usize) {
        while self.cursor < end {
            if b[self.cursor] == b'\\' {
                self.cursor += 1
            } else {
                self.brace(b[self.cursor])
            }
            self.cursor += 1
        }
    }
}
