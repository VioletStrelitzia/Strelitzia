//! Project one source range into styled text. Media anchors, visible offsets
//! and source mapping use one ordered list of parts in all display modes.
use super::{
    Document, Ink, LINE_WINDOW_CHARS, LONG_LINE_BYTES, Mark, Media, Mode, Pending, Row, Span, mark,
    shifted,
};
use std::{borrow::Cow, ops::Range};
use violet_core::{Rope, line_range};

pub const OBJECT_ANCHOR: &str = "\u{a0}";

/// Part and mark indices remain valid when a cached projection is relocated.
/// The mark owns the media source. The part owns its source-to-visual mapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MediaAnchor {
    part: usize,
    mark: usize,
}

#[derive(Default, Debug, Clone, PartialEq)]
pub struct Projection {
    pub start: usize,
    pub end: usize,
    pub row: Row,
    pub hidden: bool,
    pub text: String,
    pub parts: Vec<Part>,
    media: Vec<MediaAnchor>,
    /// Multiple fragments in one column correspond to explicit line breaks.
    pub cells: Vec<(usize, std::sync::Arc<Projection>)>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub source: Range<usize>,
    pub visible: Range<usize>,
    pub ink: Ink,
}

impl Document {
    pub fn line(
        &self,
        text: &Rope,
        line: usize,
        mode: Mode,
        active: Option<usize>,
        start_col: usize,
    ) -> Projection {
        self.project(text, line, mode, active, start_col, &Pending::default())
    }
    pub fn project(
        &self,
        text: &Rope,
        line: usize,
        mode: Mode,
        active: Option<usize>,
        start_col: usize,
        pending: &Pending,
    ) -> Projection {
        let mut r = line_range(text, line);
        let orig = r.clone();
        if r.len() > LONG_LINE_BYTES {
            let base = text.byte_to_char(r.start);
            let end = text.byte_to_char(r.end);
            r.start = text.char_to_byte((base + start_col).min(end));
            r.end = text.char_to_byte((base + start_col + LINE_WINDOW_CHARS).min(end));
        }
        let raw: Cow<'_, str> = text.byte_slice(r.clone()).into();
        let mapped = pending.map(line);
        let (old, delta) = mapped.unwrap_or((line, 0));
        let mode = if !self.trusted_line(old) {
            Mode::Source
        } else {
            mode
        };
        // Long lines are projected through a moving window. The enclosing
        // code block still owns the scroll position of that window.
        let windowed = r != orig && !self.rows.block(&old).is_some_and(|row| row.code);
        let mut row = if mode == Mode::Source || windowed {
            Row::default()
        } else if mapped.is_none() {
            self.pending_row(text, line, pending).unwrap_or_default()
        } else {
            self.rows.projected(old, r.start, delta).unwrap_or_default()
        };
        if let Some(g) = row.group.as_mut() {
            g.start = g.start.min(r.start);
            g.end = g.end.min(text.len_bytes()).max(r.end);
        }
        let active = if mode == Mode::Live { active } else { None };
        let editing =
            |outer: &Range<usize>| active.is_some_and(|c| outer.start <= c && c <= outer.end);
        let edit_group =
            row.group.as_ref().is_some_and(editing) || (row.table.is_some() && editing(&r));
        let mut p = Projection::empty(r.clone());
        p.hidden = (row.fence || row.separator) && !edit_group;
        if p.hidden {
            return p;
        }
        if let Some(table) = &row.table {
            if !row.separator && p.project_cells(&raw, &row, table.align.len(), active) {
                p.row = row;
            } else {
                p.cells.clear();
                p.push_text(&raw, r.start, Ink::Normal);
            }
            return p;
        }
        let slice_start = r.start;
        // Replacing the list prefix below still leaves the entire body available
        // for inline math. Only a window into a very long line is incomplete.
        let complete = orig == r;
        if mode != Mode::Source && !row.code && !editing(&r) && complete {
            let trimmed = raw.trim_start();
            let start = r.end - trimmed.len();
            if let Some((marker, glyph)) = [
                ("- [x] ", "☑ "),
                ("- [X] ", "☑ "),
                ("- [ ] ", "☐ "),
                ("- ", "• "),
                ("* ", "• "),
                ("+ ", "• "),
            ]
            .iter()
            .find(|(prefix, _)| trimmed.starts_with(*prefix))
            {
                p.push(&raw[..start - r.start], r.start..start, Ink::Normal);
                p.push(glyph, start..start + marker.len(), Ink::ListMarker);
                r.start = start + marker.len();
            }
        }
        if mode == Mode::Source || row.code {
            if row.quote
                && !editing(&r)
                && let Some(prefix) = row.marks.first()
            {
                r.start = prefix.inner.start.clamp(r.start, r.end);
            }
            if let Some(json) = &self.json
                && mapped.is_some()
            {
                json.paint(
                    &mut p,
                    &raw[r.start - slice_start..],
                    r,
                    delta,
                    self.snapshot(),
                );
                p.row = row;
                return p;
            }
            if mapped.is_none()
                && mode == Mode::Source
                && let Some(colors) = self.pending_colors(pending, text, line, &r)
            {
                p.push_code(&raw[r.start - slice_start..], r, &colors, 0);
                p.row = row;
                return p;
            }
            let (colors, shift) = if mapped.is_none() {
                (&[][..], 0)
            } else if self.fences.is_empty() {
                (self.colors.as_slice(), delta)
            } else {
                let first = self.fences.partition_point(|f| f.lines.end <= old);
                match self.fences.get(first).filter(|f| f.lines.contains(&old)) {
                    Some(fence) => (
                        fence.spans.as_ref(),
                        self.rows.group_start(old) as isize + fence.offset as isize + delta,
                    ),
                    None => (&[][..], 0),
                }
            };
            p.push_code(&raw[r.start - slice_start..], r, colors, shift);
            p.row = row;
            return p;
        }
        p.inline(
            &raw[r.start - slice_start..],
            r.clone(),
            row,
            active,
            complete,
        );
        p
    }
}

impl Projection {
    pub fn empty(source: Range<usize>) -> Self {
        Self {
            start: source.start,
            end: source.end,
            ..Default::default()
        }
    }

    /// Shift source coordinates only. Layout and all visible offsets stay valid.
    pub fn relocate(&mut self, start: usize) {
        let delta = start as isize - self.start as isize;
        self.start = start;
        self.end = self.end.saturating_add_signed(delta);
        self.row.shift(delta);
        for part in &mut self.parts {
            part.source = shifted(&part.source, delta);
        }
        for (_, cell) in &mut self.cells {
            let at = cell.start.saturating_add_signed(delta);
            std::sync::Arc::make_mut(cell).relocate(at);
        }
    }

    pub fn same_runs(&self, other: &Self) -> bool {
        self.row.heading == other.row.heading
            && self.row.header == other.row.header
            && self.row.quote == other.row.quote
            && self.text == other.text
            && self.parts.len() == other.parts.len()
            && self
                .parts
                .iter()
                .zip(&other.parts)
                .all(|(a, b)| a.visible == b.visible && a.ink == b.ink)
    }
    pub fn estimated_bytes(&self) -> usize {
        size_of::<Self>()
            + self.text.capacity()
            + self.parts.capacity() * size_of::<Part>()
            + self.media.capacity() * size_of::<MediaAnchor>()
            + self.row.marks.capacity() * size_of::<Mark>()
            + self
                .row
                .marks
                .iter()
                .map(|m| {
                    m.link.as_deref().map_or(0, str::len)
                        + match &m.media {
                            Some(Media::Image(s) | Media::Formula(s, _)) => s.len(),
                            Some(Media::Diagram(s)) => s.len(),
                            None | Some(Media::BookImage { .. }) => 0,
                        }
                })
                .sum::<usize>()
            + self
                .cells
                .iter()
                .map(|(_, c)| 32 + c.estimated_bytes())
                .sum::<usize>()
    }
    pub(super) fn inline(
        &mut self,
        raw: &str,
        r: Range<usize>,
        mut row: Row,
        active: Option<usize>,
        math: bool,
    ) {
        let editing =
            |outer: &Range<usize>| active.is_some_and(|c| outer.start <= c && c <= outer.end);
        if math && (raw.contains("\\(") || raw.contains("\\[")) {
            let mut code: Vec<_> = row
                .marks
                .iter()
                .filter(|m| m.ink == Ink::Code)
                .map(|m| m.outer.clone())
                .collect();
            code.sort_unstable_by_key(|r| r.start);
            let mut end = 0;
            for range in &mut code {
                end = end.max(range.end);
                range.end = end;
            }
            for (open, close, block) in [("\\(", "\\)", false), ("\\[", "\\]", true)] {
                let mut from = 0;
                while let Some(i) = raw[from..].find(open) {
                    let left = from + i;
                    let Some(j) = raw[left + 2..].find(close) else {
                        break;
                    };
                    let right = left + 2 + j;
                    from = right + 2;
                    let at = r.start + left;
                    if code
                        .partition_point(|s| s.start <= at)
                        .checked_sub(1)
                        .is_some_and(|i| code[i].end > at)
                    {
                        continue;
                    }
                    let mut m = mark(
                        r.start + left..r.start + from,
                        r.start + left..r.start + left,
                        Ink::Code,
                    );
                    m.media = Some(Media::Formula(raw[left + 2..right].into(), block));
                    row.marks.push(m);
                }
            }
        }
        // The insertion point immediately after ')' belongs to the prose.
        let reveal =
            |m: &Mark| editing(&m.outer) && (m.link.is_none() || active != Some(m.outer.end));
        if row.rule && !editing(&r) {
            self.row = row;
            return;
        }
        row.rule = false;
        if !self.flat_inline(raw, &r, &row.marks, reveal) {
            self.nested_inline(raw, r, &row.marks, reveal);
        }
        self.row = row;
    }

    // Parser-order, disjoint spans need neither an endpoint sort nor an active set.
    fn flat_inline(
        &mut self,
        raw: &str,
        r: &Range<usize>,
        marks: &[Mark],
        reveal: impl Fn(&Mark) -> bool,
    ) -> bool {
        let mut end = r.start;
        for m in marks {
            if m.outer.start < end
                || m.outer.end > r.end
                || m.media.is_some()
                || m.ink == Ink::Normal
                || m.inner.is_empty()
                || m.inner.start < m.outer.start
                || m.inner.end > m.outer.end
                || ![m.outer.start, m.inner.start, m.inner.end, m.outer.end]
                    .into_iter()
                    .all(|at| raw.is_char_boundary(at - r.start))
            {
                return false;
            }
            end = m.outer.end;
        }
        if marks.len() >= 8 {
            self.text.reserve(raw.len().min(marks.len() * 8));
            self.parts.reserve_exact(marks.len() * 2 + 1);
        }
        let expand_tabs = raw.as_bytes().contains(&b'\t');
        let mut emit = |range: Range<usize>, ink: Ink| {
            let value = &raw[range.start - r.start..range.end - r.start];
            if expand_tabs {
                self.push_text(value, range.start, ink);
            } else {
                self.push(value, range, ink);
            }
        };
        let mut at = r.start;
        for m in marks {
            let bounds = if reveal(m) { &m.inner } else { &m.outer };
            emit(at..bounds.start, Ink::Normal);
            emit(m.inner.clone(), m.ink);
            at = bounds.end;
        }
        emit(at..r.end, Ink::Normal);
        true
    }

    fn nested_inline(
        &mut self,
        raw: &str,
        r: Range<usize>,
        marks: &[Mark],
        reveal: impl Fn(&Mark) -> bool,
    ) {
        let mut hidden = vec![];
        let mut styles = Vec::new();
        let mut objects = Vec::new();
        for (index, m) in marks.iter().enumerate() {
            if !reveal(m) {
                if m.media.is_some() {
                    objects.push((m.outer.start, index));
                    hidden.push(m.outer.clone());
                    continue;
                }
                hidden.push(m.outer.start..m.inner.start);
                hidden.push(m.inner.end..m.outer.end);
            }
            if m.ink != Ink::Normal {
                styles.push(Span {
                    range: m.inner.clone(),
                    ink: m.ink,
                });
            }
        }
        if hidden.is_empty() && styles.is_empty() {
            self.push_text(raw, r.start, Ink::Normal);
            return;
        }
        // Sweep span endpoints once. Hidden delimiters take priority, then the
        // last style emitted by the parser, including for overlapping marks.
        let mut edges = Vec::with_capacity((hidden.len() + styles.len()) * 2 + 1);
        let mut add = |range: &Range<usize>, id: usize| {
            let a = range.start.max(r.start);
            let b = range.end.min(r.end);
            if a < b && raw.is_char_boundary(a - r.start) && raw.is_char_boundary(b - r.start) {
                edges.push((a, id, true));
                edges.push((b, id, false));
            }
        };
        for h in hidden {
            add(&h, 0);
        }
        for (i, s) in styles.iter().enumerate() {
            add(&s.range, i + 1);
        }
        edges.push((r.end, 0, true));
        edges.sort_unstable();
        // Backslash-delimited math is discovered after the Markdown pass.
        // Emit anchors in source order in the same pass as the text. A single
        // non-breaking space gives the shaper a cluster in the surrounding
        // font. Its nominal advance is replaced when the object is measured.
        objects.sort_unstable();
        let mut objects = objects.into_iter().peekable();
        let mut object_end = r.start;
        let mut active = std::collections::BTreeSet::new();
        let mut depth = 0usize;
        let mut start = r.start;
        for (at, id, enter) in edges {
            if start < at && depth == 0 {
                let ink = active
                    .last()
                    .map_or(Ink::Normal, |&i: &usize| styles[i].ink);
                self.push_text(&raw[start - r.start..at - r.start], start, ink);
            }
            while let Some((_, mark)) = objects.next_if(|&(pos, _)| pos <= at) {
                let range = &marks[mark].outer;
                if range.start == at && at < r.end && at >= object_end {
                    self.media.push(MediaAnchor {
                        part: self.parts.len(),
                        mark,
                    });
                    self.push(OBJECT_ANCHOR, range.clone(), Ink::Object);
                    object_end = range.end;
                }
            }
            start = at;
            if id == 0 {
                if enter { depth += 1 } else { depth -= 1 }
            } else if enter {
                active.insert(id - 1);
            } else {
                active.remove(&(id - 1));
            }
        }
    }
}

impl Projection {
    // Syntax spans are ordered and disjoint, unlike nested Markdown marks.
    fn push_code(&mut self, raw: &str, range: Range<usize>, colors: &[Span], delta: isize) {
        let source = shifted(&range, -delta);
        let first = colors.partition_point(|span| span.range.end <= source.start);
        let mut offset = 0;
        for span in &colors[first..] {
            if span.range.start >= source.end {
                break;
            }
            let start = span.range.start.saturating_sub(source.start);
            let end = span.range.end.min(source.end) - source.start;
            if !raw.is_char_boundary(start) || !raw.is_char_boundary(end) {
                continue;
            }
            self.push_text(&raw[offset..start], range.start + offset, Ink::Normal);
            self.push_text(&raw[start..end], range.start + start, span.ink);
            offset = end;
        }
        self.push_text(&raw[offset..], range.start + offset, Ink::Normal);
    }
    pub(super) fn push_text(&mut self, mut text: &str, mut at: usize, ink: Ink) {
        while let Some((before, after)) = text.split_once('\t') {
            self.push(before, at..at + before.len(), ink);
            at += before.len();
            self.push("    ", at..at + 1, Ink::Muted);
            at += 1;
            text = after;
        }
        self.push(text, at..at + text.len(), ink);
    }
    fn push(&mut self, value: &str, source: Range<usize>, ink: Ink) {
        if value.is_empty() {
            return;
        }
        let start = self.text.len();
        self.text.push_str(value);
        self.parts.push(Part {
            source,
            visible: start..self.text.len(),
            ink,
        });
    }
    pub fn objects(&self) -> impl ExactSizeIterator<Item = (usize, &Media)> {
        self.media
            .iter()
            .map(|a| (a.part, self.row.marks[a.mark].media.as_ref().unwrap()))
    }

    /// Substitute labels only while loading, on an unsupported expression, or
    /// for a native fallback. The normal rendered projection stays immutable.
    pub fn replace_objects(&mut self, labels: &[(usize, String)]) {
        let mut labels = labels.iter().peekable();
        let mut text = String::with_capacity(self.text.len());
        for (index, part) in self.parts.iter_mut().enumerate() {
            let start = text.len();
            if let Some((_, label)) = labels.next_if(|(i, _)| *i == index) {
                debug_assert_eq!(part.ink, Ink::Object);
                text.push_str(label);
            } else {
                text.push_str(&self.text[part.visible.clone()]);
            }
            part.visible = start..text.len();
        }
        debug_assert!(labels.next().is_none());
        self.text = text;
    }
    pub fn source(&self, v: usize) -> usize {
        for part in &self.parts {
            if v <= part.visible.end {
                // The right edge of a collapsed label is an insertion point in the prose.
                if v == part.visible.end
                    && part.source.end < self.end
                    && let Some(link) = self.row.marks.iter().find(|m| {
                        m.link.is_some()
                            && m.inner.end == part.source.end
                            && self.visible(m.outer.end) == v
                    })
                {
                    return link.outer.end;
                }
                return part.source.start
                    + map(
                        v.saturating_sub(part.visible.start),
                        part.visible.len(),
                        part.source.len(),
                    );
            }
        }
        self.parts.last().map_or(self.start, |p| p.source.end)
    }
    pub fn visible(&self, b: usize) -> usize {
        for p in &self.parts {
            if b <= p.source.end {
                return p.visible.start
                    + map(
                        b.saturating_sub(p.source.start),
                        p.source.len(),
                        p.visible.len(),
                    );
            }
        }
        self.parts.last().map_or(0, |part| part.visible.end)
    }
}
fn map(offset: usize, from: usize, to: usize) -> usize {
    if from == to {
        offset.min(to)
    } else if offset * 2 >= from {
        to
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Alignment;
    use violet_core::Change;

    #[test]
    fn flat_runs_match_the_endpoint_sweep() {
        let raw = "甲 **中文**\t[x](a) *italic* `code` ~~end~~";
        let text = Rope::from_str(raw);
        let doc = Document::markdown(&text, || false);
        let marks = &doc.rows.projected(0, 0, 0).unwrap().marks;
        for (at, _) in raw.char_indices().chain([(raw.len(), ' ')]) {
            let reveal =
                |m: &Mark| m.outer.contains(&at) || (at == m.outer.end && m.link.is_none());
            let mut expected = Projection::default();
            expected.nested_inline(raw, 0..raw.len(), marks, reveal);
            let mut actual = Projection::default();
            assert!(actual.flat_inline(raw, &(0..raw.len()), marks, reveal));
            assert_eq!(actual, expected, "caret {at}");
        }
    }

    #[test]
    fn live_link_stays_collapsed_until_the_caret_enters_it() {
        let link = "[中文](https://example.org/path?q=abc)";
        let mut text = Rope::from_str(&format!("示例 {link}"));
        let doc = Document::markdown(&text, || false);
        let mut pending = Pending::default();
        let end = text.len_bytes();
        let show = |t: &Rope, p: &Pending, at| doc.project(t, 0, Mode::Live, Some(at), 0, p);
        let mut expected = String::from("示例 中文");
        let collapsed = show(&text, &pending, end);
        assert_eq!(collapsed.text, expected);
        assert_eq!(collapsed.source(expected.len()), end);
        for input in [" ", "n", "i", "好"]
            .into_iter()
            .chain(std::iter::repeat_n("a", 65))
        {
            let at = text.len_bytes();
            text.insert(text.len_chars(), input);
            pending.record(
                &text,
                1,
                &[Change {
                    range: at..at,
                    inserted: input.len(),
                }],
            );
            expected.push_str(input);
            let live = show(&text, &pending, text.len_bytes());
            assert_eq!(live.text, expected);
            assert_eq!(live.visible(text.len_bytes()), expected.len());
            assert_eq!(
                live.row.marks[0].link.as_deref(),
                Some("https://example.org/path?q=abc")
            );
        }
        assert_eq!(show(&text, &pending, end).text, expected);
        assert_eq!(show(&text, &pending, end - 1).text, text.to_string());
    }

    #[test]
    fn table_and_list() {
        let t = Rope::from_str(
            "| **长度** | Unit |\n|:---:|---:|\n| **长度** | `米` \\| cm<br>[参考](units.md) |\n\n- [x] **done**",
        );
        let doc = Document::markdown(&t, || false);
        let head = doc.line(&t, 0, Mode::Reading, None, 0);
        let row = doc.line(&t, 2, Mode::Reading, None, 0);
        assert_eq!(
            head.row.table.unwrap().align,
            [Alignment::Center, Alignment::Right]
        );
        assert!(doc.line(&t, 1, Mode::Reading, None, 0).hidden);
        let cell = &row.cells[0].1;
        assert_eq!(cell.text, "长度");
        assert_eq!(cell.parts[0].ink, Ink::Strong);
        assert_eq!(cell.source(3), t.line_to_byte(2) + 7);
        assert_eq!(row.cells[1].1.text, "米 | cm");
        assert_eq!(row.cells[2].1.text, "参考");
        assert_eq!(
            row.cells[2].1.row.marks[0].link.as_deref(),
            Some("units.md")
        );
        let inside = doc.line(&t, 2, Mode::Live, Some(cell.source(3)), 0);
        assert_eq!(inside.cells[0].1.text, cell.text);
        let editing = doc.line(&t, 2, Mode::Live, Some(cell.source(0) - 1), 0);
        assert_eq!(editing.cells[0].1.text, "**长度**");
        assert_eq!(editing.cells[1].1.text, "米 | cm");
        let mut changed = t.clone();
        let at = cell.source(3);
        changed.insert(t.byte_to_char(at), "a");
        let mut pending = Pending::default();
        pending.record(
            &changed,
            t.len_lines(),
            &[Change {
                range: at..at,
                inserted: 1,
            }],
        );
        let live = doc.project(&changed, 2, Mode::Live, Some(at + 1), 0, &pending);
        assert_eq!(live.cells[0].1.text, "长a度");
        assert_eq!(live.cells[2].1.source(0), row.cells[2].1.source(0) + 1);
        let list = doc.line(&t, 4, Mode::Reading, None, 0);
        assert_eq!(list.text, "☑ done");
        assert_eq!(list.parts[0].ink, Ink::ListMarker);
        assert_eq!(list.source(list.text.len()), t.len_bytes() - 2);
    }
    #[test]
    fn mixed_math_in_lists_keeps_source_order() {
        let raw = r"- 参数 \(\sigma\) 和 $G_x$，`\(code\)` 保持原样。";
        let text = Rope::from_str(raw);
        let doc = Document::markdown(&text, || false);
        for mode in [Mode::Live, Mode::Reading] {
            let p = doc.line(&text, 0, mode, None, 0);
            assert_eq!(p.media.len(), 2);
            assert_eq!(
                p.text.replace(OBJECT_ANCHOR, "□"),
                r"• 参数 □ 和 □，\(code\) 保持原样。"
            );
            for ((i, _), expected) in p.objects().zip([r"\(\sigma\)", "$G_x$"]) {
                let part = &p.parts[i];
                assert_eq!(&raw[part.source.clone()], expected);
                assert_eq!(&p.text[part.visible.clone()], OBJECT_ANCHOR);
                assert_eq!(p.visible(part.source.start), part.visible.start);
                assert_eq!(p.source(part.visible.end), part.source.end);
            }
        }
        assert_eq!(doc.line(&text, 0, Mode::Source, None, 0).text, raw);
    }

    #[test]
    fn anchors_survive_relocation_and_source_reveal() {
        let raw = "甲$P（x，y）$$z$乙";
        let t = Rope::from_str(raw);
        let doc = Document::markdown(&t, || false);
        let mut p = doc.line(&t, 0, Mode::Reading, None, 0);
        let anchors = p.media.clone();
        assert_eq!(anchors.len(), 2);
        assert_eq!(p.text, format!("甲{OBJECT_ANCHOR}{OBJECT_ANCHOR}乙"));
        let source = p.text.clone();
        for delta in [43, 8, 0] {
            p.relocate(delta);
            assert_eq!(p.text, source);
            assert_eq!(p.media, anchors);
            for (i, m) in p.objects() {
                let part = &p.parts[i];
                let r = part.source.start - delta..part.source.end - delta;
                let Media::Formula(s, _) = m else { panic!() };
                assert_eq!(raw[r].trim_matches('$'), s);
                assert_eq!(p.source(part.visible.start), part.source.start);
                assert_eq!(p.source(part.visible.end), part.source.end);
                assert_eq!(p.visible(part.source.start), part.visible.start);
                assert_eq!(p.visible(part.source.end), part.visible.end);
            }
        }
        let live = doc.line(&t, 0, Mode::Live, Some("甲$P".len()), 0);
        assert_eq!(live.text, format!("甲$P（x，y）${OBJECT_ANCHOR}乙"));
        assert_eq!(live.objects().len(), 1);
        assert_eq!(doc.line(&t, 0, Mode::Source, None, 0).text, raw);
    }

    #[test]
    fn pending_keeps_unedited_paragraphs() {
        let mut t = Rope::from_str("first\n\n**中文** [go](f.rs:2)");
        let d = Document::markdown(&t, || false);
        let mut pending = Pending::default();
        let insert = "新增\n";
        t.insert(0, insert);
        pending.record(
            &t,
            3,
            &[Change {
                range: 0..0,
                inserted: insert.len(),
            }],
        );
        let p = d.project(&t, 3, Mode::Live, None, 0, &pending);
        assert_eq!(p.text, "中文 go");
        assert_eq!(p.source(0), t.line_to_byte(3) + 2);
        assert_eq!(d.project(&t, 0, Mode::Live, None, 0, &pending).text, "新增");
    }
    #[test]
    fn live_mapping() {
        let t = Rope::from_str("# 标题\n**hello** and [go](a.rs:2)\n");
        let d = Document::markdown(&t, || false);
        let p = d.line(&t, 1, Mode::Live, None, 0);
        assert_eq!(p.text, "hello and go");
        assert_eq!(p.source(2), t.line_to_byte(1) + 4);
        assert_eq!(p.visible(p.source(2)), 2);
        assert_eq!(
            d.line(&t, 1, Mode::Live, Some(t.line_to_byte(1) + 2), 0)
                .text,
            "**hello** and go"
        );
    }
    #[test]
    fn multiline_math_and_code() {
        let t = Rope::from_str(
            "$$\na+b\n$$\n```rust\nlet a = 1;\n```\n\n> ```rust\n> let b = 2;\n> ```\n",
        );
        let d = Document::markdown(&t, || false);
        assert_eq!(d.line(&t, 0, Mode::Reading, None, 0).media.len(), 1);
        assert!(d.line(&t, 1, Mode::Reading, None, 0).hidden);
        assert!(d.rows.block(&4).unwrap().code);
        let quoted = d.line(&t, 8, Mode::Reading, None, 0);
        assert_eq!(quoted.text, "let b = 2;");
        assert_eq!(quoted.source(0), t.line_to_byte(8) + 2);
        assert!(quoted.parts.iter().any(|part| part.ink == Ink::Number));
        assert!(d.line(&t, 9, Mode::Reading, None, 0).hidden);
    }
}
