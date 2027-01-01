//! Cells hold source spans including padding. An omitted cell is a zero-sized
//! span at the physical end of the row, just past the newline.
use super::*;
use source::spaces;
fn cells(s: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut a = usize::from(s.starts_with('|'));
    std::iter::from_fn(move || {
        let mut i = a;
        while i < s.len() {
            i += memchr::memchr(b'|', &s.as_bytes()[i..]).unwrap_or(s.len() - i);
            if i == s.len() || i == 0 || s.as_bytes()[i - 1] != b'\\' {
                break;
            }
            i += 1;
        }
        if a >= s.len() {
            return None;
        }
        let range = a..i;
        a = i + 1;
        (i != s.len() || !s[range.clone()].trim_matches(spaces).is_empty()).then_some(range)
    })
}
pub(super) fn possible_header(head: &str) -> bool {
    head.contains('|') && head.bytes().rev().take_while(|v| *v == b'\\').count() % 2 == 0
}
pub(super) fn alignment(src: &Source<'_>, separator: Line, head: &str) -> Option<Vec<Alignment>> {
    if !possible_header(head) {
        return None;
    }
    let (line, columns) = separator.content(src);
    if columns > 3 || separator.is_lazy() {
        return None;
    }
    check_separator(head, &line.raw(src))
}

/// The container scanner and the row emitter must agree when a table
/// starts and stops. Nested prefixes are already stripped by each caller.
pub(super) fn check_separator(head: &str, s: &str) -> Option<Vec<Alignment>> {
    if !s.contains('|') {
        return None;
    }
    let mut result = vec![];
    for r in cells(s) {
        let c = s[r.clone()].trim_matches(spaces);
        if c == ":" && r.end == s.len() {
            result.push(Alignment::Left);
            continue;
        }
        let start = c.starts_with(':');
        let dashes = &c[start as usize..];
        let end = dashes.contains(':');
        if !dashes.contains('-')
            || dashes
                .bytes()
                .any(|b| !matches!(b, b'-' | b':' | b' ' | b'\t'))
            || result.len() >= 4096
        {
            return None;
        }
        result.push(match (start, end) {
            (false, false) => Alignment::None,
            (true, true) => Alignment::Center,
            (true, false) => Alignment::Left,
            (false, true) => Alignment::Right,
        })
    }
    (!result.is_empty() && result.len() == cells(head).count()).then_some(result)
}
pub(super) fn body(raw: &str, pad: usize) -> bool {
    !raw.is_empty() && raw.trim_end_matches(spaces) != "|" && (pad > 3 || !block::breaks(raw, true))
}

impl<'a> Parser<'a, '_> {
    pub(super) fn table(&mut self, rows: Rows, scope: Scope, head: Line, align: Vec<Alignment>) {
        let mut end = 2;
        let cols = align.len();
        let mut implicit: usize = 0;
        while end < rows.len() {
            if self.check(end) {
                return;
            }
            let (line, pad) = rows[end].content(&self.source);
            let raw = line.raw(&self.source);
            if !body(&raw, pad) {
                break;
            }
            if cols > 16 {
                implicit += cols.saturating_sub(cells(&raw).take(cols).count());
                if implicit > 262144 {
                    break;
                }
            }
            end += 1;
        }
        let table = rows.sub(0..end);
        self.resume(rows, end, scope);
        self.open(
            Tag::Table(align),
            head.a as usize..table.last().unwrap().after as usize,
        );
        if !self.collect {
            self.tasks.push(Action::Table(table, cols, true))
        }
    }
    pub(super) fn grid_row(&mut self, mut rows: Rows, cols: usize, head: bool) {
        let line = rows[0].content(&self.source).0;
        rows.range.start += if head { 2 } else { 1 };
        if !rows.is_empty() {
            self.tasks.push(Action::Table(rows, cols, false))
        }
        let row = if head { Tag::TableHead } else { Tag::TableRow };
        let close = row.end();
        self.emit(Event::Start(row), line.range());
        let raw = line.raw(&self.source);
        let mut spans = cells(&raw);
        let base = line.a as usize;
        for col in 0..cols {
            if self.check(col) {
                return;
            }
            let span = if let Some(r) = spans.next() {
                base + r.start..base + r.end
            } else {
                line.after as usize..line.after as usize
            };
            self.emit(Event::Start(Tag::TableCell), span.clone());
            if !span.is_empty() {
                self.cell_content(&raw, base, span.clone())
            }
            self.emit(Event::End(TagEnd::TableCell), span)
        }
        self.emit(Event::End(close), line.range());
    }
}
