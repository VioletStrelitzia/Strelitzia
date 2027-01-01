//! Inline high-precedence tokens are recognized left-to-right. Runs are
//! resolved only when their bracket scope is known.
use super::*;
mod atoms;
mod brackets;
mod emphasis;
mod text;
use source::spaces;
use text::Text;

#[derive(Default)]
pub(super) struct Scratch {
    runs: Vec<emphasis::Run>,
    brackets: Vec<brackets::Bracket>,
}
// ASCII controls Markdown syntax. Skip a whole word when all of its
// bytes belong to non-ASCII UTF-8. The scalar tail uses the same test.
const SPECIAL: [bool; 256] = {
    let mut tab = [false; 256];
    let markers = b"\n\r\\&`$*~_![]<|";
    let mut n = 0;
    while n < markers.len() {
        tab[markers[n] as usize] = true;
        n += 1
    }
    tab
};
#[inline]
fn skip(text: &[u8]) -> usize {
    let mut n = 0;
    const HIGH: u64 = 0x8080_8080_8080_8080;
    while n < text.len() {
        if SPECIAL[text[n] as usize] {
            break;
        }
        if text[n] >= 128 {
            while n + 8 <= text.len()
                && u64::from_ne_bytes(text[n..n + 8].try_into().unwrap()) & HIGH == HIGH
            {
                n += 8
            }
            if n == text.len() || SPECIAL[text[n] as usize] {
                break;
            }
        }
        n += 1
    }
    n
}

struct Inline<'a, 'p> {
    text: Text<'a>,
    source: &'p Source<'a>,
    out: &'p mut VecDeque<Spanned<'a>>,
    refs: &'p links::Definitions,
    stop: &'p dyn Fn() -> bool,
    runs: Vec<emphasis::Run>,
    brackets: Vec<brackets::Bracket>,
    ticks: atoms::Ticks,
    link_cutoff: usize,
    wiki_cutoff: usize,
    wiki_pair: Option<(brackets::Bracket, brackets::Bracket, usize)>,
    math_scope: Option<atoms::MathScope>,
}
fn empty<'a>() -> Spanned<'a> {
    (Event::Text(Cow::Borrowed("")), 0..0)
}
impl<'a> Parser<'a, '_> {
    pub(super) fn single_text(&mut self, raw: Cow<'a, str>, span: Range<usize>, base: usize) {
        if self.collect || span.is_empty() {
            return;
        }
        let cut = span.start - base..span.end - base;
        let value = match raw {
            Cow::Borrowed(s) => Cow::Borrowed(&s[cut]),
            Cow::Owned(mut s) => {
                // Reuse the copy made for block classification at a Rope seam.
                s.truncate(cut.end);
                s.drain(..cut.start);
                Cow::Owned(s)
            }
        };
        self.tokens(Text::flat_text(value, span.start, false));
    }
    pub(super) fn inlines(&mut self, lines: &[Line], cell: bool) {
        if self.collect {
            return;
        }
        let text = Text::new(&self.source, lines, cell);
        self.tokens(text);
    }
    pub(super) fn cell_content(&mut self, s: &Cow<'a, str>, base: usize, span: Range<usize>) {
        if let Cow::Borrowed(value) = s {
            let padded = &value[span.start - base..span.end - base];
            let tail = padded.trim_start_matches(source::spaces);
            let word = tail.trim_end_matches(source::spaces);
            if word.is_empty() {
                return;
            }
            let start = span.end - tail.len();
            if !word.contains('\\') {
                self.tokens(Text::flat_text(Cow::Borrowed(word), start, true));
                return;
            }
        }
        self.inlines(&[Line::new(span.start, span.end, span.end)], true)
    }
    fn tokens(&mut self, text: Text<'a>) {
        let first = skip(&text.value.as_bytes()[..text.value.len().min(8192)]);
        if first == text.value.len() {
            if first > 0 {
                let span = text.range(0..first);
                self.emit(Event::Text(text.value), span)
            }
            return;
        }
        if first == 0
            && text.flat()
            && text.value.len() < 8192
            && let Some((tag, inside)) = leaf(&text.value)
        {
            let span = text.range(0..text.value.len());
            let end = tag.end();
            self.emit(Event::Start(tag), span.clone());
            self.emit(Event::Text(text.part(inside.clone())), text.range(inside));
            self.emit(Event::End(end), span);
            return;
        }
        let mut tokenizer = Inline {
            text,
            source: &self.source,
            refs: &self.refs,
            out: &mut self.out,
            stop: self.stop,
            runs: std::mem::take(&mut self.scratch.runs),
            brackets: std::mem::take(&mut self.scratch.brackets),
            ticks: atoms::Ticks::default(),
            link_cutoff: 0,
            wiki_cutoff: 0,
            wiki_pair: None,
            math_scope: None,
        };
        if !tokenizer.scan(first) {
            self.cancelled = true
        }
        if tokenizer.runs.capacity() <= 1024 {
            tokenizer.runs.clear();
            self.scratch.runs = tokenizer.runs
        }
        if tokenizer.brackets.capacity() <= 1024 {
            tokenizer.brackets.clear();
            self.scratch.brackets = tokenizer.brackets
        }
    }
}
impl<'a> Inline<'a, '_> {
    // A token in a stitched line often fits one of the original leaves.
    // Never re-slice verbatim bytes after prefix or table escape removal.
    #[inline]
    fn part(&self, r: Range<usize>) -> Cow<'a, str> {
        if let Cow::Borrowed(s) = &self.text.value {
            return Cow::Borrowed(&s[r]);
        }
        if self.text.flat() {
            let span = self.text.range(r);
            self.source.get(span.start, span.end)
        } else {
            self.text.part(r)
        }
    }
    fn emit(&mut self, e: Event<'a>, r: Range<usize>) {
        let span = self.text.range(r);
        self.out.push_back((e, span))
    }
    #[inline(always)]
    fn plain(&mut self, a: usize, z: usize) {
        if a >= z {
            return;
        }
        if self.text.flat() {
            let r = self.text.range(a..z);
            self.out.push_back((Event::Text(self.part(a..z)), r));
        } else {
            self.mapped_text(a, z)
        }
    }
    fn mapped_text(&mut self, a: usize, z: usize) {
        if self.text.cell {
            let mut left = a;
            for next in self.text.pieces(a, z) {
                self.out.push_back((
                    Event::Text(self.part(left..next)),
                    self.text.range(left..next),
                ));
                left = next;
            }
        } else {
            self.emit(Event::Text(self.part(a..z)), a..z)
        }
    }
    fn direct_leaf(&mut self, at: usize) -> Option<usize> {
        if !self.brackets.is_empty() || self.wiki_pair.is_some() {
            return None;
        }
        if self.text.value.as_bytes().get(at + 1) == Some(&b'[') {
            return self.wiki_leaf(at);
        }
        let (tag, label, z) = direct(&self.text.value, at)?;
        self.emit(Event::Start(tag), at..z);
        self.plain(label.start, label.end);
        self.emit(Event::End(TagEnd::Link), at..z);
        Some(z)
    }
    // Resolve plain, self-contained wiki targets before allocating provisional
    // slots. Nested syntax, escapes and a second bar need the bracket stack.
    fn wiki_leaf(&mut self, at: usize) -> Option<usize> {
        let b = self.text.value.as_bytes();
        let a = at + 2;
        let limit = b.len().min(a + 512);
        let end = a + skip(&b[a..limit]);
        if a == end {
            return None;
        }
        let alias = b.get(end) == Some(&b'|');
        let (lo, hi) = if alias {
            let lo = end + 1;
            (lo, lo + skip(b.get(lo..limit)?))
        } else {
            (a, end)
        };
        if b.get(hi..hi + 2) != Some(b"]]") {
            return None;
        }
        let z = hi + 2;
        self.emit(
            Event::Start(Tag::Link {
                link_type: LinkType::WikiLink { has_pothole: alias },
                dest_url: self.part(a..end),
                title: "".into(),
            }),
            at..z,
        );
        self.plain(lo, hi);
        self.emit(Event::End(TagEnd::Link), at..z);
        self.link_cutoff = z;
        self.wiki_cutoff = z;
        Some(z)
    }
    fn linebreak(&mut self, start: usize, i: usize, slash: bool) -> usize {
        let s = &self.text.value;
        let z = i + 1 + usize::from(s[i..].starts_with("\r\n"));
        let next = s.len() - s[z..].trim_start_matches(spaces).len();
        let end = if slash {
            i - 1
        } else {
            start + s[start..i].trim_end_matches(spaces).len()
        };
        self.plain(start, end);
        if slash || i - end >= 2 {
            self.emit(Event::HardBreak, end..z)
        } else {
            self.emit(Event::SoftBreak, i..z)
        }
        next
    }
    fn scan(&mut self, mut i: usize) -> bool {
        let mut a = 0;
        let mut budget = 8192;
        while i < self.text.value.len() {
            if i >= budget {
                budget = i + 8192;
                if (self.stop)() {
                    return false;
                }
            }
            let bytes = self.text.value.as_bytes();
            if !SPECIAL[bytes[i] as usize] {
                i += skip(&bytes[i..budget.min(bytes.len())]);
                continue;
            }
            let c = bytes[i];
            let next = self.text.value.as_bytes().get(i + 1).copied();
            if c == b'\r' || c == b'\n' {
                i = self.linebreak(a, i, false);
                a = i;
                continue;
            }
            if c == b'\\' && matches!(next, Some(b'\r' | b'\n')) {
                i = self.linebreak(a, i + 1, true);
                a = i;
                continue;
            }
            if c == b'!' && next != Some(b'[')
                || c == b'|' && self.brackets.is_empty() && self.wiki_pair.is_none()
            {
                i += 1;
                continue;
            }
            self.plain(a, i);
            let done = match c {
                b'\\' if next.is_some_and(|b| b.is_ascii_punctuation()) => {
                    self.plain(i + 1, i + 2);
                    Some(i + 2)
                }
                b'&' => unicode::entity(&self.text.value[i..]).map(|(n, t)| {
                    self.emit(Event::Text(t), i..i + n);
                    i + n
                }),
                b'`' => Some(self.code(i)),
                b'$' => self.math(i),
                b'*' | b'~' | b'_' => Some(self.run(i)),
                b'[' => self.direct_leaf(i).or_else(|| Some(self.bracket(i, false))),
                b'!' => Some(self.bracket(i, true)),
                b']' => self.close(i),
                b'<' => self.angle(i),
                b'|' => {
                    self.plain(i, i + 1);
                    Some(i + 1)
                }
                _ => None,
            };
            if let Some(z) = done {
                i = z;
                a = z
            } else {
                a = i;
                i += 1
            }
        }
        self.plain(a, i);
        self.pair(0);
        true
    }
}

fn direct<'a>(text: &Cow<'a, str>, at: usize) -> Option<(Tag<'a>, Range<usize>, usize)> {
    let label = at + 1;
    let b = text.as_bytes();
    let end = label + skip(&b[label..(label + 512).min(b.len())]);
    if b.get(end..end + 2) != Some(b"](") {
        return None;
    }
    let target = links::direct(text, end + 1)?;
    Some((
        Tag::Link {
            link_type: target.kind,
            dest_url: target.dest,
            title: target.title,
        },
        label..end,
        end + 1 + target.extra,
    ))
}

// A complete, isolated, non-nested emphasis span has no ambiguous flanks.
// Any other marker, escape, entity or whitespace edge uses the normal stack.
fn leaf<'a>(s: &Cow<'a, str>) -> Option<(Tag<'a>, Range<usize>)> {
    let bytes = s.as_bytes();
    if s.starts_with('[') && s.ends_with(')') {
        let (tag, label, end) = direct(s, 0)?;
        return (end == s.len()).then_some((tag, label));
    }
    let &c @ (b'*' | b'_') = bytes.first()? else {
        return None;
    };
    let cut = if bytes.get(1) == Some(&c) { 2 } else { 1 };
    if bytes.len() <= 2 * cut || bytes[..cut] != bytes[bytes.len() - cut..] {
        return None;
    }
    let r = cut..bytes.len() - cut;
    let body = &s[r.clone()];
    if body.starts_with(char::is_whitespace)
        || body.ends_with(char::is_whitespace)
        || skip(body.as_bytes()) != body.len()
    {
        return None;
    }
    Some((if cut == 1 { Tag::Emphasis } else { Tag::Strong }, r))
}
