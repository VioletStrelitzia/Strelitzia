//! A complete one-line container is safe to commit at its closing event.
//! Keep just its current row outside the BTree until then. Physical offsets
//! can be packed even when references prevent an isolated incremental edit.
use super::*;

impl Rows {
    // Only the real closing paragraph event can certify an inner line.
    // The outer quote already owns its prefix mark. Nested blocks, loose
    // continuations, tables, and multiline paragraphs retain their context.
    pub(crate) fn finish_quoted_text(
        &mut self,
        s: &Input<'_>,
        cursor: &mut source_lines::SourceLines,
        span: Range<usize>,
    ) {
        if span.start < 2
            || span.len() > LONG_LINE_BYTES
            || span.is_empty()
            || s.byte(span.start - 2) != b'>'
            || s.byte(span.start - 1) != b' '
        {
            return;
        }
        let r = s.trimmed(span);
        if r.is_empty() {
            return;
        }
        let (line, base, next) = cursor.at(s.rope, s, r.start);
        if base + 2 != r.start || r.end > next {
            return;
        }
        let Some(row) = self.block(&line) else { return };
        if row.quote
            && !row.code
            && !row.fence
            && row.table.is_none()
            && row.heading == 0
            && row.group.is_none()
            && !row.separator
            && !row.rule
            && Self::independent_paragraph(Some(row), &s.slice(r.clone()), r.start)
        {
            self.finish_paragraph(line, base);
        }
    }
}

#[derive(Default)]
pub(crate) struct InlineRow {
    active: Option<Active>,
    row: Row,
}

struct Active {
    line: usize,
    base: usize,
    depth: usize,
    span: Range<usize>,
}

impl InlineRow {
    pub fn begin(
        &mut self,
        index: &mut source_lines::SourceLines,
        source: &Input<'_>,
        range: Range<usize>,
        depth: usize,
    ) {
        if range.is_empty() || self.active.is_some() {
            return;
        }
        let (line, base, next) = index.at(source.rope, source, range.start);
        // A list item can own the following blank line. Never scan the
        // trailing whitespace of a large container to classify its opening.
        if range.end > next + 2 {
            return;
        }
        let span = source.trimmed(range);
        if !span.is_empty() && span.end <= next {
            self.active = Some(Active {
                line,
                base,
                depth,
                span,
            });
        }
    }

    #[inline]
    pub fn row<'a>(&'a mut self, rows: &'a mut Rows, line: usize) -> &'a mut Row {
        if self.active.as_ref().is_some_and(|a| a.line == line) {
            &mut self.row
        } else {
            rows.row_mut(line)
        }
    }

    #[inline]
    pub fn closes(&self, depth: usize) -> bool {
        self.active.as_ref().is_some_and(|a| a.depth == depth)
    }

    pub fn commit(&mut self, rows: &mut Rows, s: &Input<'_>, end: TagEnd) {
        let a = self.active.take().unwrap();
        let row = &mut self.row;
        let isolated = if end == TagEnd::Paragraph && a.span.len() <= LONG_LINE_BYTES {
            let raw = s.slice(a.span.clone());
            Rows::independent_paragraph(Some(row), &raw, a.span.start)
        } else {
            false
        };
        let table = end == TagEnd::TableRow;
        // Ordinary text has no visual row, but a safe edit still needs the bit.
        let present =
            table || !row.marks.is_empty() || row.rule || row.code || row.quote || row.heading != 0;
        if !isolated && !present {
            return;
        }
        let page = rows.building_page(a.line);
        let at = (a.line % PAGE) as u8;
        if isolated {
            page.isolated |= 1 << at;
        }
        if !present {
            return;
        }
        let p = Arc::make_mut(&mut page.rows);
        if table && p.table_at(a.line).is_none() {
            // A second or unsupported table has no compact body. In the
            // former case begin_table already installed its own metadata.
            if !row.marks.is_empty() {
                p.blocks.entry(at).or_default().marks.append(&mut row.marks);
            }
        } else if p.fits(at, a.base, row) && !p.blocks.contains_key(&at) {
            p.store(at, a.base, row);
            row.marks.clear();
            row.heading = 0;
            row.quote = false;
        } else {
            if table {
                row.table = p.table.clone();
            }
            p.blocks.insert(at, std::mem::take(row));
        }
        if row.marks.capacity() > 256 {
            row.marks = Vec::new()
        }
    }
}
