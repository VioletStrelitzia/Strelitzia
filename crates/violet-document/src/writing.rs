//! Markdown commands build a single source transaction for all carets.
use super::{Document, LONG_LINE_BYTES, Table};
use std::{collections::BTreeSet, ops::Range};
use violet_core::{Buffer, Change, Edit, Rope, Selection, Transaction, line_range};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Continue,
    Indent,
    Outdent,
    Task,
    InsertRow,
    DeleteRow,
    InsertColumn,
    DeleteColumn,
}

struct Prefix {
    start: usize,
    end: usize,
    indent: usize,
    next: String,
    task: Option<usize>,
}
fn space(c: char) -> bool {
    matches!(c, ' ' | '\t')
}
fn prefix(raw: &str) -> Option<Prefix> {
    let mut s = raw.trim_start_matches(space);
    let mut quote = 0;
    while let Some(after) = s.strip_prefix('>') {
        s = after.strip_prefix(' ').unwrap_or(after);
        quote = raw.len() - s.len();
        s = s.trim_start_matches(space);
    }
    let start = raw.len() - s.len();
    if start > 256 {
        return None;
    }
    let (n, mut next) = if s.starts_with(['-', '+', '*']) {
        (1, s[..1].to_owned())
    } else {
        let digits = s.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) || !s[digits..].starts_with(['.', ')']) {
            return None;
        }
        let v = s[..digits].parse::<u32>().ok()? + 1;
        let width = if s.starts_with('0') { digits } else { 0 };
        (digits + 1, format!("{v:0width$}{}", &s[digits..digits + 1]))
    };
    if !s[n..].starts_with(space) {
        return None;
    }
    let mut rest = s[n..].trim_start_matches(space);
    next.push_str(&s[n..s.len() - rest.len()]);
    let task = if matches!(rest.get(..3), Some("[ ]" | "[x]" | "[X]"))
        && (rest.len() == 3 || rest[3..].starts_with(space))
    {
        let pos = raw.len() - rest.len() + 1;
        next.push_str("[ ] ");
        rest = rest[3..].trim_start_matches(space);
        Some(pos)
    } else {
        None
    };
    if next.len() > 256 {
        return None;
    }
    Some(Prefix {
        start,
        indent: quote,
        end: raw.len() - rest.len(),
        next,
        task,
    })
}

fn apply(
    buf: &mut Buffer,
    sel: &mut Vec<Selection>,
    mut ops: Vec<(Range<usize>, String)>,
    restore: bool,
) -> Result<Vec<Change>, &'static str> {
    ops.sort_by_key(|op| op.0.start);
    ops.dedup();
    let edits = ops
        .iter()
        .map(|(range, s)| Edit {
            range: range.clone(),
            replacement: s,
        })
        .collect();
    let mut old = sel.clone();
    let changes = buf.apply(
        sel,
        Transaction {
            base_revision: buf.revision(),
            edits,
        },
    )?;
    if restore {
        for s in &mut old {
            s.adjust(&changes)
        }
        *sel = old;
    } else {
        sel.truncate(1.max(old.len()));
    }
    Ok(changes)
}
fn active_lines(t: &Rope, sel: &[Selection]) -> Result<BTreeSet<usize>, &'static str> {
    let mut lines = BTreeSet::new();
    for s in sel {
        let r = s.range();
        let first = t.byte_to_line(r.start);
        let end = t.byte_to_line(r.end);
        let last = if first < end && r.end == t.line_to_byte(end) {
            end - 1
        } else {
            end
        };
        if last - first >= 16384 {
            return Err("Too many selected lines");
        }
        lines.extend(first..=last);
        if lines.len() > 16384 {
            return Err("Too many selected lines");
        }
    }
    Ok(lines)
}
impl Document {
    /// Use the same table and list rules as the editing commands.
    pub fn writing_targets(&self, t: &Rope, pos: usize) -> (bool, bool) {
        let line = t.byte_to_line(pos);
        let range = line_range(t, line);
        if !self.trusted_line(line)
            || range.len() > LONG_LINE_BYTES
            || self.rows.block(&line).is_some_and(|r| r.code)
        {
            return (false, false);
        }
        let table = self
            .rows
            .projected(line, t.line_to_byte(line), 0)
            .is_some_and(|row| row.table.is_some());
        (prefix(&t.byte_slice(range).to_string()).is_some(), table)
    }
    pub fn task_at(&self, t: &Rope, pos: usize) -> bool {
        let line = t.byte_to_line(pos);
        let r = line_range(t, line);
        if !self.trusted_line(line)
            || r.len() > LONG_LINE_BYTES
            || self.rows.block(&line).is_some_and(|r| r.code)
        {
            return false;
        }
        let raw = t.byte_slice(r.clone()).to_string();
        prefix(&raw).is_some_and(|p| {
            p.task.is_some() && (r.start + p.start..r.start + p.end).contains(&pos)
        })
    }

    pub fn write_markdown(
        &self,
        buf: &mut Buffer,
        sel: &mut Vec<Selection>,
        action: Action,
    ) -> Result<Option<Vec<Change>>, &'static str> {
        let t = buf.text();
        if sel
            .iter()
            .any(|s| !self.trusted_line(t.byte_to_line(s.range().start)))
        {
            return Ok(None);
        }
        if matches!(
            action,
            Action::InsertRow | Action::DeleteRow | Action::InsertColumn | Action::DeleteColumn
        ) {
            if sel.len() != 1 {
                return Err("Select a single table cell");
            }
            let at = sel[0].head;
            let line = t.byte_to_line(at);
            let row = self
                .rows
                .projected(line, t.line_to_byte(line), 0)
                .ok_or("Place the caret in a table")?;
            let table = row.table.ok_or("Place the caret in a table")?;
            let ops = table_ops(t, buf.newline(), &table, line, at, action)?;
            return apply(buf, sel, ops, true).map(Some);
        }
        let mut ops = vec![];
        if action == Action::Continue {
            for selection in sel.iter() {
                let r = selection.range();
                let line = t.byte_to_line(r.start);
                let lr = line_range(t, line);
                if lr.len() > LONG_LINE_BYTES || self.rows.block(&line).is_some_and(|r| r.code) {
                    return Ok(None);
                }
                let raw = t.byte_slice(lr.clone()).to_string();
                let mut mark = raw
                    .chars()
                    .take_while(|c| space(*c))
                    .take(256)
                    .collect::<String>();
                if let Some(list) = prefix(&raw).filter(|m| r.start >= lr.start + m.end) {
                    if raw[list.end..].trim().is_empty() && r.is_empty() {
                        ops.push((lr.start + list.start..lr.end, String::new()));
                        continue;
                    }
                    mark = raw[..list.start].to_owned() + &list.next;
                } else if let Some(rest) = raw.trim_start_matches(space).strip_prefix('>') {
                    if rest.trim().is_empty() && r.is_empty() {
                        ops.push((lr.start + mark.len()..lr.end, String::new()));
                        continue;
                    }
                    if rest.starts_with(' ') {
                        mark.push_str("> ")
                    }
                }
                ops.push((r, format!("{}{mark}", buf.newline())));
            }
        } else {
            for line in active_lines(t, sel)? {
                let r = line_range(t, line);
                if !self.trusted_line(line)
                    || r.len() > LONG_LINE_BYTES
                    || self.rows.block(&line).is_some_and(|r| r.code)
                {
                    return Ok(None);
                }
                let raw = t.byte_slice(r.clone()).to_string();
                let Some(m) = prefix(&raw) else {
                    return Ok(None);
                };
                let at = r.start + m.indent;
                match action {
                    Action::Indent => ops.push((at..at, "    ".to_owned())),
                    Action::Outdent => {
                        let n = if raw[m.indent..].starts_with('\t') {
                            1
                        } else {
                            (m.start - m.indent).min(4)
                        };
                        if n > 0 {
                            ops.push((at..at + n, String::new()))
                        }
                    }
                    Action::Task => {
                        if let Some(check) = m.task {
                            let pos = r.start + check;
                            ops.push((
                                pos..pos + 1,
                                if t.byte(pos) == b' ' { "x" } else { " " }.to_owned(),
                            ));
                        } else {
                            let pos = r.start + m.end;
                            ops.push((pos..pos, "[ ] ".into()))
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
        apply(buf, sel, ops, action != Action::Continue).map(Some)
    }
}

fn cells(s: &str) -> Vec<Range<usize>> {
    let mut start = s.len() - s.trim_start().len();
    start += usize::from(s[start..].starts_with('|'));
    let mut cols = vec![];
    let mut escape = false;
    for (pos, c) in s.bytes().enumerate().skip(start) {
        if c == b'|' && !escape {
            cols.push(start..pos);
            start = pos + 1
        }
        escape = c == b'\\' && !escape;
    }
    if !s[start..].trim().is_empty() {
        cols.push(start..s.len())
    }
    cols
}
type Operations = Vec<(Range<usize>, String)>;
fn table_ops(
    t: &Rope,
    nl: &str,
    table: &Table,
    line: usize,
    at: usize,
    action: Action,
) -> Result<Operations, &'static str> {
    let n = table.align.len();
    let head = table.lines.start;
    let last = table.lines.end;
    if !table.lines.contains(&line) || last > t.len_lines() || n == 0 || table.lines.len() > 16384 {
        return Err("Table too large");
    }
    let mut ops = vec![];
    let range = line_range(t, line);
    if range.len() > LONG_LINE_BYTES {
        return Err("Table row too long");
    }
    let raw = t.byte_slice(range.clone()).to_string();
    let trim = raw.trim_start();
    if trim.starts_with('>') {
        return Err("Edit quoted tables in source");
    }
    if action == Action::InsertRow {
        let paste = t.line_to_byte((line + 1).max(head + 2));
        let row = format!("{}|{}", &raw[..raw.len() - trim.len()], "   |".repeat(n));
        let value =
            if paste == t.len_bytes() && paste > 0 && !matches!(t.byte(paste - 1), b'\n' | b'\r') {
                format!("{nl}{row}")
            } else {
                format!("{row}{nl}")
            };
        return Ok(vec![(paste..paste, value)]);
    }
    if action == Action::DeleteRow {
        if line < head + 2 {
            return Err("The table header cannot be removed");
        }
        return Ok(vec![(range.start..t.line_to_byte(line + 1), String::new())]);
    }
    if action == Action::DeleteColumn && n <= 1 {
        return Err("Keep at least one column");
    }
    if action == Action::InsertColumn && n >= 128 {
        return Err("Table too wide");
    }
    let col = cells(&raw)
        .iter()
        .position(|r| at <= range.start + r.end)
        .unwrap_or(n - 1);
    for i in table.lines.clone() {
        let r = line_range(t, i);
        if r.len() > LONG_LINE_BYTES {
            return Err("Table row too long");
        }
        let s = t.byte_slice(r.clone()).to_string();
        let cols = cells(&s);
        if cols.len() != n || col >= n || s.trim_start().starts_with('>') {
            return Err("Use source for irregular tables");
        }
        let cell = &cols[col];
        let end = r.start + cell.end;
        if action == Action::InsertColumn {
            ops.push((
                end..end,
                if i == head + 1 { "| --- " } else { "|   " }.to_owned(),
            ));
        } else {
            let start = r.start + cell.start;
            let removed = if col + 1 < n {
                start..end + 1
            } else {
                start - 1..end
            };
            ops.push((removed, String::new()));
        }
    }
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn edit(raw: &str, at: usize, action: Action) -> String {
        let mut buf = Buffer::new(Rope::from_str(raw));
        let mut sel = vec![Selection::at(at)];
        let d = Document::markdown(buf.text(), || false);
        assert!(
            d.write_markdown(&mut buf, &mut sel, action)
                .unwrap()
                .is_some()
        );
        let value = buf.text().to_string();
        buf.history(&mut sel, false);
        assert_eq!(buf.text().to_string(), raw);
        assert_eq!(sel, [Selection::at(at)]);
        value
    }
    #[test]
    fn ordered_tasks_quotes_and_empty_items() {
        for (a, b) in [
            ("- [x] 中文", "- [x] 中文\n- [ ] "),
            ("009) A", "009) A\n010) "),
            ("  - ", "  "),
            ("> - [ ] ", "> "),
            ("a\r\n- 项", "a\r\n- 项\r\n- "),
            ("字段:", "字段:\n"),
        ] {
            assert_eq!(edit(a, a.len(), Action::Continue), b)
        }
        assert_eq!(edit("- [X] a", 3, Action::Task), "- [ ] a");
        assert_eq!(edit("  - a", 4, Action::Indent), "      - a");
        assert_eq!(edit("  - a", 4, Action::Outdent), "- a");
    }

    #[test]
    fn table_edits_preserve_escapes_and_original_line_endings() {
        let a = "| A | B |\r\n| --- | :---: |\r\n| $x$ | a\\|b |";
        let at = a.find("$x$").unwrap();
        assert_eq!(
            edit(a, at, Action::InsertColumn),
            "| A |   | B |\r\n| --- | --- | :---: |\r\n| $x$ |   | a\\|b |"
        );
        assert_eq!(
            edit(a, at, Action::DeleteColumn),
            "| B |\r\n| :---: |\r\n| a\\|b |"
        );
        assert_eq!(
            edit(a, at, Action::DeleteRow),
            "| A | B |\r\n| --- | :---: |\r\n"
        );
        assert_eq!(edit(a, at, Action::InsertRow), format!("{a}\r\n|   |   |"));
    }
}
