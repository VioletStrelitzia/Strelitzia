//! Table structure is shared across rows. Only projected rows allocate cells.
use super::{Ink, Projection, Row, mark};
use std::ops::Range;
pub use violet_markdown::Alignment;

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub align: Vec<Alignment>,
    pub lines: Range<usize>,
}

impl Projection {
    pub(super) fn project_cells(
        &mut self,
        raw: &str,
        row: &Row,
        count: usize,
        active: Option<usize>,
    ) -> bool {
        let mut content = raw.trim_start();
        if row.quote {
            while let Some(rest) = content.strip_prefix('>') {
                content = rest.trim_start();
            }
        }
        let mut from = raw.len() - content.len();
        from += usize::from(raw[from..].starts_with('|'));
        let mut escaped = false;
        let mut col = 0;
        for (i, byte) in raw.bytes().enumerate().skip(from) {
            if byte == b'|' && !escaped {
                if col == count {
                    return false;
                }
                if !self.cell(raw, from..i, col, row, active) {
                    return false;
                }
                col += 1;
                from = i + 1;
            }
            escaped = byte == b'\\' && !escaped;
        }
        if !raw[from..].trim().is_empty() {
            if col == count {
                return false;
            }
            if !self.cell(raw, from..raw.len(), col, row, active) {
                return false;
            }
        }
        !self.cells.is_empty()
    }

    fn cell(
        &mut self,
        raw: &str,
        range: Range<usize>,
        col: usize,
        row: &Row,
        active: Option<usize>,
    ) -> bool {
        let s = &raw[range.clone()];
        let begin = range.end - s.trim_start().len();
        let end = begin + s.trim().len();
        let mut start = begin;
        let breaks = raw[begin..end]
            .match_indices('<')
            .filter_map(|(i, _)| {
                let i = begin + i;
                let br = ["<br>", "<br/>", "<br />"].into_iter().find(|br| {
                    raw[i..end]
                        .get(..br.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(br))
                })?;
                let at = self.start + i;
                (!row
                    .marks
                    .iter()
                    .any(|m| m.ink == Ink::Code && m.outer.contains(&at)))
                .then_some((i, br.len()))
            })
            .chain([(end, 0)]);
        for (i, skip) in breaks {
            if self.cells.len() >= 256 {
                return false;
            }
            let r = self.start + start..self.start + i;
            let mut cell = Row::default();
            cell.marks.extend(
                row.marks
                    .iter()
                    .filter(|m| {
                        m.outer.start < r.end
                            && m.outer.end > r.start
                            && !(row.quote && m.ink == Ink::Normal)
                    })
                    .cloned(),
            );
            for (j, _) in raw[start..i].match_indices("\\|") {
                let at = r.start + j;
                cell.marks.push(mark(at..at + 1, at..at, Ink::Normal));
            }
            let mut fragment = Projection::empty(r.clone());
            // A click on the label keeps the typography and pointer position stable.
            // Moving into a delimiter exposes just that mark for editing.
            let reveal = active.filter(|b| {
                !cell
                    .marks
                    .iter()
                    .any(|m| m.media.is_none() && m.inner.start <= *b && *b <= m.inner.end)
            });
            fragment.inline(&raw[start..i], r, cell, reveal, true);
            fragment.row.header = row.header;
            self.cells.push((col, fragment.into()));
            start = i + skip;
        }
        true
    }
}
