//! Certify a single long scope before deferring its entire body.
//! A negative result always leaves the normal token pass untouched.
use super::*;

impl Inline<'_, '_> {
    #[inline(never)]
    pub(super) fn terminal(&mut self, at: usize) -> Option<(TagEnd, Range<usize>)> {
        let text = &self.text.value;
        let raw = text.as_bytes();
        let end = raw.len();
        if end - at < 4096 || self.wiki_pair.is_some() || self.text.cell {
            return None;
        }
        let (slot, tag, start, close, width, link) = if self.brackets.is_empty() {
            let (slot, mark, width, tag) = self.single_opener()?;
            let close = end - width;
            if !raw[close..].iter().all(|&c| c == mark) || !plain_end(text, close) {
                return None;
            }
            // No earlier run can steal the closer. The last marker cannot
            // be inside code or math: no closing tick/dollar can follow it.
            if !clear(&raw[at..close], [mark, b'[', b'<'], self.stop) {
                return None;
            }
            (slot, tag, self.out.range(slot).start, close, width, false)
        } else {
            if !raw.ends_with(b")") || !self.runs.is_empty() {
                return None;
            }
            // Only a short inline destination that consumes the whole
            // suffix. No following tick/dollar/angle can hide the bracket.
            let from = at.max(end - 1024);
            let close = from + memchr::memrchr(b']', &raw[from..])?;
            if !plain_end(text, close)
                || memchr::memchr3(b'`', b'$', b'>', &raw[close + 1..]).is_some()
                || !clear(&raw[at..close], [b'[', b']', b'<'], self.stop)
            {
                return None;
            }
            let (slot, start, tag) = self.terminal_label(close)?;
            (slot, tag, self.text.locate(start), close, 1, true)
        };
        let span = start..self.text.range(close..end).end;
        let ending = tag.end();
        self.out.set(slot, (Event::Start(tag), span.clone()));
        if width == 2 {
            self.out.set(slot + 1, empty());
        }
        // The regular scanner handles the entire interior, including
        // multiline math, escapes, quoted continuations and code. Preserve
        // the original bracket-specific token boundaries around pipes.
        self.future = Future {
            literal_pipes: link || self.future.literal_pipes,
            ..Default::default()
        };
        match &mut self.text.value {
            Cow::Borrowed(s) => *s = &s[..close],
            Cow::Owned(s) => s.truncate(close),
        }
        Some((ending, span))
    }
}

// A normal, non-space predecessor gives a right flank at EOF and keeps
// truncation from changing a neighbouring delimiter, escape or break.
fn plain_end(s: &str, at: usize) -> bool {
    !SPECIAL[s.as_bytes()[at - 1] as usize]
        && s[..at]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace())
}

fn clear(body: &[u8], [a, b, c]: [u8; 3], stop: &dyn Fn() -> bool) -> bool {
    body.chunks(8192)
        .all(|part| !stop() && memchr::memchr3(a, b, c, part).is_none())
}
