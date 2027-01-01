//! Checkpoints may only be created between root containers. A size limit
//! can stop us formatting a container, but can never *create* a boundary.
use super::*;
use crate::source::spaces;
#[derive(Clone, Copy, Default)]
pub(super) struct Frontier {
    fence: Option<(u8, usize)>,
    html: Option<html::End>,
    after_blank: bool,
    indented: bool,
    literal: bool,
    paragraph: bool,
}
#[derive(Default)]
pub(super) struct Features {
    pub definitions: bool,
    pub special: usize,
    pub max_cols: usize,
    pub raw: bool,
}

impl Frontier {
    pub fn accepts(&self, s: &str) -> bool {
        if self.fence.is_some() || self.html.is_some() || s.is_empty() || s.starts_with(spaces) {
            return false;
        }
        // ATX at column 0 interrupts paragraphs, tables and lazy continuations.
        // Blank lines do not separate siblings of a loose list.
        block::heading(s).is_some()
            || self.after_blank
                && containers::marker(s).is_none()
                && !s.starts_with(['-', '*', '+'])
    }
    pub fn consume(&mut self, line: &str, features: &mut Features) -> Option<u8> {
        let (prefix, pad) = source::indent(line.as_bytes(), 0);
        let s = &line[prefix..];
        if let Some(end) = self.html {
            if matches!(end, html::End::Blank) && s.is_empty() {
                self.html = None;
                self.after_blank = true
            } else if end.finished(s) {
                self.html = None
            }
            return None;
        }
        if let Some(delim) = self.fence {
            if pad <= 3 && block::closes(s, delim) {
                self.fence = None
            }
            return None;
        }
        if s.is_empty() {
            self.after_blank = true;
            self.paragraph = false;
            return None;
        }
        self.after_blank = false;
        if pad == 0 {
            self.indented = false
        }
        if pad >= 4 {
            self.literal = !self.paragraph;
            return None;
        }
        self.literal = false;
        if !self.indented {
            if let Some(mark) = block::fence(s) {
                self.paragraph = false;
                self.fence = Some(mark);
                return None;
            }
            if s.starts_with('<')
                && let Some(end) = html::block(s, self.paragraph)
            {
                self.paragraph = false;
                if !end.finished(s) {
                    self.html = Some(end)
                }
                return None;
            }
        }
        self.indented |=
            containers::marker(s).is_some() || s.starts_with("[^") && links::footnote(s).is_some();
        let heading = (!self.indented).then(|| block::heading(s)).flatten();
        self.paragraph = heading.is_none() && !block::rule(s) && !s.starts_with('>');
        features.definitions |= s.contains("]:");
        let columns = memchr::memchr_iter(b'|', s.as_bytes()).count();
        features.max_cols = features.max_cols.max(columns);
        features.special += columns + memchr::memchr3_iter(b'[', b'`', b'$', s.as_bytes()).count();
        heading
    }
}

/// Find a complete independent continuation for an incremental parse. The
/// suffix starts at a known boundary of the previous snapshot. Never accept
/// it while a newly opened fence or raw HTML block can absorb it.
pub(crate) fn stable(t: &Rope, range: Range<usize>, next: &str, stop: &dyn Fn() -> bool) -> bool {
    let mut state = Frontier::default();
    let mut features = Features::default();
    for (i, row) in t.lines_at(range.start).take(range.len()).enumerate() {
        if i & 63 == 0 && stop() {
            return false;
        }
        if row.len_bytes() > LINE_LIMIT {
            return false;
        }
        let s: Cow<'_, str> = row.into();
        state.consume(s.trim_end_matches(['\n', '\r']), &mut features);
    }
    !features.definitions
        && state.fence.is_none()
        && state.html.is_none()
        && (range.end == t.len_lines() || state.accepts(next))
}
impl Frontier {
    pub fn can_underline(&self, s: &str) -> bool {
        self.fence.is_none()
            && self.html.is_none()
            && !self.literal
            && !self.indented
            && block::underline(s).is_some()
    }
    pub fn title_candidate(&self) -> bool {
        self.paragraph && !self.indented
    }
}
