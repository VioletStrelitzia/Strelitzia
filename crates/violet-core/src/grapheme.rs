//! Extended grapheme boundaries (UAX #29, Unicode 18). Cursor navigation
//! starts at an arbitrary Rope byte. Layout only needs increasing byte starts.
//! Neither path flattens the Rope, allocates a boundary vector or slices a cluster.
use super::Rope;

const TABLE: &[u8] = include_bytes!("../tables/grapheme.bin");
const CLASS: u8 = 15;
const CR: u8 = 1;
const LF: u8 = 2;
const CONTROL: u8 = 3;
const EXTEND: u8 = 4;
const ZWJ: u8 = 5;
const RI: u8 = 6;
const PREPEND: u8 = 7;
const SPACING: u8 = 8;
const L: u8 = 9;
const V: u8 = 10;
const T: u8 = 11;
const LV: u8 = 12;
const LVT: u8 = 13;
const PICTOGRAPH: u8 = 16;
const INDIC: u8 = 96;
const MARK: u8 = 32;
const LINKER: u8 = 64;
const CONSONANT: u8 = 96;

#[inline]
fn properties(c: char) -> u8 {
    match c {
        ' '..='~' | '\u{3400}'..='\u{9fff}' => 0,
        '\r' => CR,
        '\n' => LF,
        '\0'..='\u{1f}' | '\u{7f}' => CONTROL,
        '\u{ac00}'..='\u{d7a3}' => {
            if (c as u32 - 0xac00).is_multiple_of(28) {
                LV
            } else {
                LVT
            }
        }
        _ => page(c as usize),
    }
}

fn page(cp: usize) -> u8 {
    // Each page starts with default properties. Only 0..1FFFF and
    // E0000..E0FFF contain non-default data in this version.
    let p = match cp >> 8 {
        n @ 0..=0x1ff => n,
        n @ 0xe00..=0xe0f => n - 0xe00 + 0x200,
        _ => return 0,
    };
    let offset = |i: usize| 529 * 2 + u16::from_le_bytes([TABLE[i * 2], TABLE[i * 2 + 1]]) as usize;
    let entries = &TABLE[offset(p)..offset(p + 1)];
    let changes = entries.as_chunks::<2>().0;
    let end = changes.partition_point(|v| v[0] <= cp as u8);
    if end == 0 { 0 } else { changes[end - 1][1] }
}

#[derive(Clone, Copy)]
enum Pair {
    Break,
    Join,
    Emoji,
    Indic,
    Regional,
}

#[inline]
fn pair(left: u8, right: u8) -> Pair {
    use Pair::*;
    if left | right == 0 {
        return Break;
    }
    match (left & CLASS, right & CLASS) {
        (CR, LF) => Join,
        (CR..=CONTROL, _) | (_, CR..=CONTROL) => Break,
        (L, L | V | LV | LVT) | (LV | V, V | T) | (LVT | T, T) => Join,
        (_, EXTEND | ZWJ | SPACING) | (PREPEND, _) => Join,
        _ if right & INDIC == CONSONANT => match left & INDIC {
            LINKER => Join,
            MARK => Indic,
            _ => Break,
        },
        (ZWJ, _) if right & PICTOGRAPH != 0 => Emoji,
        (RI, RI) => Regional,
        _ => Break,
    }
}

// The immediate left character has already been examined. These are the
// only three rules that can require context before it.
fn joins(rule: Pair, mut before: impl Iterator<Item = char>) -> bool {
    match rule {
        Pair::Emoji => before
            .find(|&c| properties(c) & CLASS != EXTEND)
            .is_some_and(|c| properties(c) & PICTOGRAPH != 0),
        Pair::Indic => before
            .find(|&c| properties(c) & INDIC != MARK)
            .is_some_and(|c| properties(c) & INDIC == LINKER),
        Pair::Regional => unreachable!("caller tracks the regional run"),
        Pair::Join => true,
        Pair::Break => false,
    }
}

/// UTF-8 starts of extended graphemes in a contiguous projected row.
/// No end sentinel. Track the parity of a whole regional-indicator run
/// so a long line of flags never rescans its prefix.
pub fn grapheme_starts(s: &str) -> impl Iterator<Item = usize> + '_ {
    // For an all-ASCII row only CRLF can join. Test the whole string:
    // even a single following combining mark can attach to an ASCII base.
    let use_ascii = s.is_ascii();
    let mut at = 0;
    let mut full = unicode_starts(s);
    std::iter::from_fn(move || {
        if !use_ascii {
            return full.next();
        }
        let byte = *s.as_bytes().get(at)?;
        let start = at;
        at += 1;
        if byte == b'\r' && s.as_bytes().get(at) == Some(&b'\n') {
            at += 1;
        }
        Some(start)
    })
}

fn unicode_starts(s: &str) -> impl Iterator<Item = usize> + '_ {
    let mut prev = CONTROL;
    let mut prior = 0;
    let mut odd = false;
    s.char_indices().filter_map(move |(i, ch)| {
        let p = properties(ch);
        let boundary = match pair(prev, p) {
            Pair::Break => true,
            Pair::Join => false,
            Pair::Regional => !odd,
            rule => !joins(rule, s[..prior].chars().rev()),
        };
        odd = p == RI && !odd;
        prev = p;
        prior = i;
        boundary.then_some(i)
    })
}

#[derive(Clone, Copy)]
struct Leaf<'a> {
    text: &'a Rope,
    chunk: &'a str,
    base: usize,
}

impl<'a> Leaf<'a> {
    #[inline]
    fn at(text: &'a Rope, byte: usize) -> Self {
        let (chunk, base, ..) = text.chunk_at_byte(byte);
        Self { text, chunk, base }
    }
    #[inline]
    fn adjacent(&mut self, offset: usize, forward: bool) -> char {
        let byte = if forward { offset } else { offset - 1 };
        if byte.wrapping_sub(self.base) >= self.chunk.len() {
            *self = Self::at(self.text, byte);
        }
        let i = offset - self.base;
        if forward {
            self.chunk[i..].chars().next().unwrap()
        } else {
            self.chunk[..i].chars().next_back().unwrap()
        }
    }
    fn before(mut self, mut end: usize) -> impl Iterator<Item = char> + 'a {
        std::iter::from_fn(move || {
            if end == 0 {
                return None;
            }
            let c = self.adjacent(end, false);
            end -= c.len_utf8();
            Some(c)
        })
    }
}

/// Clamp arbitrary bytes to the preceding UTF-8 boundary with one tree walk.
pub fn boundary(text: &Rope, byte: usize) -> usize {
    if byte >= text.len_bytes() {
        return text.len_bytes();
    }
    let leaf = Leaf::at(text, byte);
    leaf.base + leaf.chunk.floor_char_boundary(byte - leaf.base)
}

/// Adjacent extended grapheme. A word operation retains the same leaf
/// while iterating, including across combining marks and surrogate pairs.
pub fn grapheme(text: &Rope, byte: usize, forward: bool) -> usize {
    walk(text, byte, forward, Motion::One)
}

pub fn word_step(text: &Rope, byte: usize, forward: bool) -> usize {
    walk(text, byte, forward, Motion::SameClass)
}

/// The editor treats Unicode letters, numbers and underscores as a word.
/// Its grouping policy is intentionally separate from grapheme boundaries.
pub fn word_range(text: &Rope, byte: usize) -> std::ops::Range<usize> {
    walk(text, byte, false, Motion::Word)..walk(text, byte, true, Motion::Word)
}

#[derive(Clone, Copy)]
enum Motion {
    One,
    SameClass,
    Word,
}

#[inline]
fn walk(text: &Rope, byte: usize, forward: bool, motion: Motion) -> usize {
    let byte = byte.min(text.len_bytes());
    let end = if forward { text.len_bytes() } else { 0 };
    if byte == end {
        return end;
    }
    let mut leaf = Leaf::at(text, if forward { byte } else { byte - 1 });
    let mut pos = leaf.base + leaf.chunk.floor_char_boundary(byte - leaf.base);
    let mut word = matches!(motion, Motion::Word).then_some(true);
    let mut flags = 0..0;
    while pos != end {
        let mut at = pos;
        let first = leaf.adjacent(at, forward);
        let mut current = first;
        loop {
            if forward {
                at += current.len_utf8()
            } else {
                at -= current.len_utf8()
            }
            if at == end {
                break;
            }
            let next = leaf.adjacent(at, forward);
            let (left, right) = if forward {
                (current, next)
            } else {
                (next, current)
            };
            match pair(properties(left), properties(right)) {
                Pair::Break => break,
                Pair::Join => (),
                Pair::Regional => {
                    // A word walk over a run of flags needs parity, not a
                    // new scan back to its beginning for every flag.
                    if !flags.contains(&(at - 4)) {
                        let n = leaf
                            .before(at - 4)
                            .take_while(|&c| properties(c) == RI)
                            .count();
                        flags = (at - 4 - 4 * n)..(at + 4);
                    }
                    flags.end = flags.end.max(at + 4);
                    if ((at - flags.start) / 4).is_multiple_of(2) {
                        break;
                    }
                }
                rule if !joins(rule, leaf.before(at - left.len_utf8())) => break,
                _ => (),
            }
            current = next;
        }
        if matches!(motion, Motion::One) {
            return at;
        }
        let base = if forward { first } else { current };
        let class = base.is_alphanumeric() || base == '_';
        if *word.get_or_insert(class) != class {
            break;
        }
        pos = at;
    }
    pos
}

#[cfg(test)]
mod tests;
