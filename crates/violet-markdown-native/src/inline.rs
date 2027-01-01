//! Inline high-precedence tokens are recognized left-to-right. Runs are
//! resolved only when their bracket scope is known.
use super::*;
pub(super) const WIDE: usize = 16 << 10;
mod atoms;
mod brackets;
mod emphasis;
mod spool;
mod terminal;
pub(super) use spool::Spool;
mod text;
use source::spaces;
use text::Text;

#[derive(Default)]
pub(super) struct Scratch {
    pub(super) key: String,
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
    out: spool::Queue<'p, 'a>,
    future: Future,
    refs: &'p links::Definitions,
    key: &'p mut String,
    projecting: bool,
    stop: &'p dyn Fn() -> bool,
    runs: Vec<emphasis::Run>,
    brackets: Vec<brackets::Bracket>,
    ticks: atoms::Ticks,
    link_cutoff: usize,
    wiki_cutoff: usize,
    wiki_pair: Option<(brackets::Bracket, brackets::Bracket, usize)>,
    math_scope: Option<atoms::MathScope>,
}
// Keep the original paragraph for lookahead (including code and math).
// Only irrevocable output is drained. One box per resumable paragraph.
pub(super) struct Pending<'a> {
    text: Text<'a>,
    at: usize,
    future: Future,
    ticks: atoms::Ticks,
    math: Option<atoms::MathScope>,
}
// A single, memoized negative proof per marker and paragraph. A raw
// marker is only a possibility (it could be escaped or inside code).
#[derive(Default, Clone, Copy)]
struct Future {
    last: [Option<usize>; 4],
    literal_pipes: bool,
}
impl Future {
    fn remains(&mut self, text: &[u8], at: usize, mark: u8, stop: &dyn Fn() -> bool) -> bool {
        let ix = match mark {
            b']' => 0,
            b'*' => 1,
            b'_' => 2,
            b'~' => 3,
            _ => unreachable!(),
        };
        if let Some(end) = self.last[ix] {
            return end > at;
        }
        let mut end = text.len();
        while end > at {
            if stop() {
                return true;
            }
            let start = at.max(end.saturating_sub(8192));
            if let Some(i) = memchr::memrchr(mark, &text[start..end]) {
                self.last[ix] = Some(start + i + 1);
                return true;
            }
            end = start;
        }
        self.last[ix] = Some(at);
        false
    }
}
enum Step {
    Done,
    Cancel,
    More(usize, Option<(TagEnd, Range<usize>)>),
}

fn empty<'a>() -> Spanned<'a> {
    (Event::Text(Cow::Borrowed("")), 0..0)
}
impl<'a> Parser<'a, '_> {
    // The block parser has already identified the complete paragraph. This
    // fast path may split output only after excluding every inline marker.
    pub(super) fn plain_lines(&mut self, lines: &[Line]) -> bool {
        for (n, line) in lines.iter().enumerate() {
            if self.check(n) {
                return false;
            }
            let raw = line.raw(&self.source);
            if skip(raw.as_bytes()) != raw.len() {
                return false;
            }
        }
        true
    }
    pub(super) fn prose(&mut self, mut rows: Rows) {
        // Keep at most 32 physical lines in the queue without changing
        // paragraph, heading or task boundaries.
        let count = rows.len().min(32);
        for (i, row) in rows[..count].iter().enumerate() {
            let raw = row.raw(&self.source);
            let s = raw.trim_start_matches(spaces);
            let start = row.z as usize - s.len();
            let end = start + s.trim_end_matches(spaces).len();
            if start < end && !self.projecting {
                let content = if s.len() == raw.len() && end == row.z as usize {
                    raw
                } else {
                    self.source.get(start, end)
                };
                self.emit(Event::Text(content), start..end)
            }
            if i + 1 < rows.len() {
                let z = row.z as usize;
                if z - end >= 2 {
                    self.emit(Event::HardBreak, end..row.after as usize)
                } else {
                    self.emit(Event::SoftBreak, z..row.after as usize)
                }
            }
        }
        if count < rows.len() {
            rows.range.start += count;
            self.tasks.push(Action::Prose(rows));
        }
    }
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
        if span.len() >= WIDE {
            self.batch(Text::flat_text(value, span.start, false), 0, 128, None)
        } else {
            self.flat_tokens(value, span.start, false);
        }
    }
    pub(super) fn inlines(&mut self, lines: &[Line], cell: bool) {
        if self.collect {
            return;
        }
        let text = Text::new(&self.source, lines, cell);
        self.tokens(text);
    }
    pub(super) fn cell_content(&mut self, s: &Cow<'a, str>, base: usize, span: Range<usize>) {
        let padded = &s[span.start - base..span.end - base];
        let tail = padded.trim_start_matches(source::spaces);
        let word = tail.trim_end_matches(source::spaces);
        if word.is_empty() {
            return;
        }
        if word.as_bytes().contains(&b'\\') {
            self.inlines(&[Line::new(span.start, span.end, span.end)], true);
            return;
        }
        let start = span.end - tail.len();
        let end = start + word.len();
        let value = match s {
            Cow::Borrowed(line) => Cow::Borrowed(&line[start - base..end - base]),
            // A row crossing a Rope seam can still lend individual cells.
            Cow::Owned(_) => self.source.get(start, end),
        };
        self.flat_tokens(value, start, true)
    }
    fn tokens(&mut self, text: Text<'a>) {
        if text.flat() {
            let span = text.range(0..text.value.len());
            self.flat_tokens(text.value, span.start, text.cell)
        } else {
            self.batch(text, 0, usize::MAX, None)
        }
    }

    // Most cells and headings are plain or have a single inline span.
    // Construct the mapped tokenizer only after ruling out both cases.
    fn flat_tokens(&mut self, value: Cow<'a, str>, start: usize, cell: bool) {
        let first = skip(&value.as_bytes()[..value.len().min(8192)]);
        let end = start + value.len();
        if first == value.len() {
            if first > 0 && !self.projecting {
                self.emit(Event::Text(value), start..end)
            }
            return;
        }
        if first == 0
            && value.len() < 8192
            && let Some((tag, inside)) = leaf(&value)
        {
            let close = tag.end();
            self.emit(Event::Start(tag), start..end);
            if !self.projecting {
                let range = start + inside.start..start + inside.end;
                let content = match value {
                    Cow::Borrowed(s) => Cow::Borrowed(&s[inside]),
                    Cow::Owned(_) => self.source.get(range.start, range.end),
                };
                self.emit(Event::Text(content), range);
            }
            self.emit(Event::End(close), start..end);
            return;
        }
        self.batch(Text::flat_text(value, start, cell), first, usize::MAX, None)
    }

    pub(super) fn rich_lines(&mut self, rows: &[Line]) {
        let text = Text::new(&self.source, rows, false);
        self.batch(text, 0, 128, None);
    }

    pub(super) fn continue_inlines(&mut self, mut state: Box<Pending<'a>>) {
        let text = std::mem::take(&mut state.text);
        self.batch(text, state.at, 128, Some(state));
    }

    fn batch(
        &mut self,
        text: Text<'a>,
        first: usize,
        limit: usize,
        mut prior: Option<Box<Pending<'a>>>,
    ) {
        let mut tokenizer = Inline {
            text,
            source: &self.source,
            refs: &self.refs,
            key: &mut self.scratch.key,
            projecting: self.projecting,
            out: spool::Queue::new(&mut self.out),
            future: Future::default(),
            stop: self.stop,
            runs: std::mem::take(&mut self.scratch.runs),
            brackets: std::mem::take(&mut self.scratch.brackets),
            ticks: atoms::Ticks::default(),
            link_cutoff: 0,
            wiki_cutoff: 0,
            wiki_pair: None,
            math_scope: None,
        };
        let start = if let Some(state) = prior.as_mut() {
            tokenizer.future = state.future;
            tokenizer.math_scope = state.math;
            tokenizer.ticks = std::mem::take(&mut state.ticks);
            state.at
        } else {
            0
        };
        match tokenizer.scan(first, start, limit) {
            Step::Cancel => self.cancelled = true,
            Step::More(at, closing) => {
                if let Some((tag, span)) = closing {
                    self.tasks.push(Action::End(tag, span));
                }
                let next = Pending {
                    text: tokenizer.text,
                    at,
                    future: tokenizer.future,
                    ticks: tokenizer.ticks,
                    math: tokenizer.math_scope,
                };
                let state = if let Some(mut state) = prior {
                    *state = next;
                    state
                } else {
                    Box::new(next)
                };
                self.tasks.push(Action::Inline(state));
            }
            Step::Done => (),
        }
        if let Some(tail) = tokenizer.out.tail
            && !self.cancelled
        {
            debug_assert!(self.replay.is_none());
            self.replay = Some(tail);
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
    // Crossings over removed prefixes or escapes use the logical string.
    #[inline]
    fn part(&self, r: Range<usize>) -> Cow<'a, str> {
        if let Cow::Borrowed(s) = &self.text.value {
            return Cow::Borrowed(&s[r]);
        }
        let span = self.text.range(r.clone());
        // Edits to the inline source only remove bytes. Equal lengths
        // prove that the span didn't cross a removed prefix or escape.
        if span.len() == r.len() {
            self.source.get(span.start, span.end)
        } else {
            self.text.part(r)
        }
    }
    fn emit(&mut self, e: Event<'a>, r: Range<usize>) {
        let span = self.text.range(r);
        if self.out.tail.is_some() {
            match e {
                Event::SoftBreak if self.out.store(span.clone(), spool::Kind::Soft) => return,
                Event::HardBreak if self.out.store(span.clone(), spool::Kind::Hard) => return,
                _ => (),
            }
        }
        self.out.push((e, span), false)
    }
    #[inline(always)]
    fn plain(&mut self, a: usize, z: usize) {
        if a >= z {
            return;
        }
        // The opening bracket reserves its own slot. Only a pending wiki
        // alias can still inspect the rest of this label. Ordinary text is
        // read from the Rope, except single stars used for CJK recovery.
        if self.projecting
            && self.wiki_pair.is_none()
            && (z - a != 1 || self.text.value.as_bytes()[a] != b'*')
        {
            return;
        }
        if self.text.cell && !self.text.flat() {
            let mut left = a;
            for right in self.text.pieces(a, z) {
                self.out.push(self.literal(left, right), true);
                left = right;
            }
        } else {
            if self.out.tail.is_some() {
                let span = self.text.range(a..z);
                if span.len() == z - a && self.out.store(span, spool::Kind::Text) {
                    return;
                }
            }
            self.out.push(self.literal(a, z), true);
        }
    }
    #[inline]
    fn literal(&self, a: usize, z: usize) -> Spanned<'a> {
        let span = self.text.range(a..z);
        let text = match &self.text.value {
            Cow::Borrowed(s) => Cow::Borrowed(&s[a..z]),
            Cow::Owned(_) if span.len() == z - a => self.source.get(span.start, span.end),
            _ => self.text.part(a..z),
        };
        (Event::Text(text), span)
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
    fn checkpoint(&mut self, at: usize) -> bool {
        let text = self.text.value.as_bytes();
        if !self.brackets.is_empty() || self.wiki_pair.is_some() {
            if self.future.remains(text, at, b']', self.stop) {
                return false;
            }
            // The opening tokens are already literal. Preserve pipe token
            // boundaries even when no actual closer remains.
            self.future.literal_pipes = true;
        }
        self.sealed() || self.no_partner(at)
    }
    fn scan(&mut self, mut i: usize, mut a: usize, mut threshold: usize) -> Step {
        let mut budget = a + 8192;
        while i < self.text.value.len() {
            if i >= budget {
                budget = i + 8192;
                if threshold != usize::MAX && self.out.len() >= 256 {
                    if i == a && self.out.len() >= threshold {
                        if self.checkpoint(i) {
                            self.pair(0);
                            return Step::More(i, None);
                        }
                        threshold = self.out.len().saturating_mul(2);
                    }
                    self.out.defer();
                }
                if (self.stop)() {
                    return Step::Cancel;
                }
            }
            let bytes = self.text.value.as_bytes();
            if !SPECIAL[bytes[i] as usize] {
                i += skip(&bytes[i..budget.min(bytes.len())]);
                continue;
            }
            let c = bytes[i];
            let next = self.text.value.as_bytes().get(i + 1).copied();
            let slash = c == b'\\' && matches!(next, Some(b'\r' | b'\n'));
            if slash || c == b'\r' || c == b'\n' {
                i = self.linebreak(a, i + usize::from(slash), slash);
                a = i;
                if self.out.len() >= threshold && i < self.text.value.len() {
                    if self.checkpoint(i) {
                        self.pair(0);
                        return Step::More(i, None);
                    }
                    if self.out.tail.is_none()
                        && let Some(closing) = self.terminal(i)
                    {
                        return Step::More(i, Some(closing));
                    }
                    self.out.defer();
                    // An open span may consume the entire paragraph. Double the
                    // interval so failed checks cannot turn into quadratic work.
                    threshold = self.out.len().saturating_mul(2);
                }
                continue;
            }
            if c == b'!' && next != Some(b'[')
                || c == b'|'
                    && !self.future.literal_pipes
                    && self.brackets.is_empty()
                    && self.wiki_pair.is_none()
            {
                i += 1;
                continue;
            }
            self.plain(a, i);
            let done = match c {
                b'[' | b'!' if self.future.literal_pipes => {
                    let z = i + 1 + usize::from(c == b'!');
                    self.plain(i, z);
                    Some(z)
                }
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
        Step::Done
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

#[cfg(test)]
mod tests;
