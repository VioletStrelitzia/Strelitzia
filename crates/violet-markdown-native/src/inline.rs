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
    pub(super) fn inlines(&mut self, lines: &[Line], cell: bool) {
        self.span_text(lines, cell, false)
    }
    pub(super) fn span_text(&mut self, lines: &[Line], cell: bool, heading: bool) {
        if self.collect {
            return;
        }
        let text = Text::new(&self.source, lines, cell, heading);
        let first = skip(&text.value.as_bytes()[..text.value.len().min(8192)]);
        if first == text.value.len() {
            if first > 0 {
                let span = text.range(0..first);
                self.emit(Event::Text(text.value), span)
            }
            return;
        }
        let mut tokenizer = Inline {
            text,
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
    fn emit(&mut self, e: Event<'a>, r: Range<usize>) {
        let span = self.text.range(r);
        self.out.push_back((e, span))
    }
    fn plain(&mut self, a: usize, z: usize) {
        if a >= z {
            return;
        }
        if self.text.cell {
            let mut left = a;
            for next in self.text.pieces(a, z) {
                self.out.push_back((
                    Event::Text(self.text.part(left..next)),
                    self.text.range(left..next),
                ));
                left = next;
            }
        } else {
            self.emit(Event::Text(self.text.part(a..z)), a..z)
        }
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
                    if next == Some(b'|') {
                        self.pipe(i + 1)
                    }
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
                b'[' | b'!' => Some(self.bracket(i, c == b'!')),
                b']' => self.close(i),
                b'<' => self.angle(i),
                b'|' => {
                    self.pipe(i);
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
