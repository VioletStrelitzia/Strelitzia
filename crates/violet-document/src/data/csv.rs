//! A short field takes one byte (7-bit length + CRLF flag). Checkpoints
//! limit random access to at most 32 additions, including variable-size fields.
//! A final virtual separator makes a cursor at EOF select the last field.
use super::{Cell, EDIT_VALUE_LIMIT, Issue, Model, Pending, Snapshot};
use std::ops::Range;
use violet_core::Rope;

const MAX_FIELDS: usize = 2_097_152;
const MAX_COLUMNS: usize = 4096;
const BLOCK: usize = 32;
const LONG: u8 = 127;
const CRLF: u8 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Checkpoint {
    byte: u32,
    long: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    fields: Vec<u8>,
    blocks: Vec<Checkpoint>,
    long: Vec<u32>,
    rows: Vec<u32>,
    columns: usize,
    pub separator: u8,
    pub header: bool,
}

#[derive(PartialEq, Eq)]
enum State {
    Start,
    Text,
    Quoted,
    AfterQuote,
}

impl Table {
    /// Reuse record boundaries only if the entire changed region belongs to
    /// one field and the replacement is still exactly one complete field.
    /// This also handles source edits, undo, and changes across Rope chunks.
    pub(super) fn update(
        prior: &Snapshot,
        pending: &Pending,
        text: &Rope,
        separator: u8,
        header: bool,
        cancelled: &impl Fn() -> bool,
    ) -> Option<Self> {
        let Model::Grid(old) = &prior.model else {
            return None;
        };
        if old.separator != separator || old.header != header || cancelled() {
            return None;
        }
        let (prefix, suffix) = pending.unchanged?;
        let cell = old.locate(prefix);
        let field = old.range(cell)?;
        let before = prior.source.len_bytes();
        let after = text.len_bytes();
        if prefix < field.start
            || before.checked_sub(suffix)? > field.end
            || prefix > after.checked_sub(suffix)?
            || after >= u32::MAX as usize
        {
            return None;
        }
        let end = after.checked_sub(before - field.end)?;
        let len = end.checked_sub(field.start)?;
        // An empty last field can delete a record or join adjacent CR and LF.
        if len == 0 || len > EDIT_VALUE_LIMIT {
            return None;
        }
        let fragment = Rope::from(text.get_byte_slice(field.start..end)?);
        let checked = Self::parse(&fragment, separator, false, cancelled).ok()?;
        if checked.fields.len() != 1 || checked.range(Cell::default())? != (0..len) {
            return None;
        }

        let ix = old.rows[cell.row] as usize + cell.col;
        let block = ix / BLOCK;
        let long_ix = old.blocks[block].long as usize
            + old.fields[block * BLOCK..ix]
                .iter()
                .filter(|&&v| v & LONG == LONG)
                .count();
        let was_long = field.len() >= LONG as usize;
        let is_long = len >= LONG as usize;
        let mut new = old.clone();
        match (was_long, is_long) {
            (true, true) => new.long[long_ix] = len as u32,
            (false, true) => new.long.insert(long_ix, len as u32),
            (true, false) => {
                new.long.remove(long_ix);
            }
            (false, false) => {}
        }
        new.fields[ix] = old.fields[ix] & CRLF | (len.min(LONG as usize) as u8);
        let delta = len as i32 - field.len() as i32;
        let extra = i32::from(is_long) - i32::from(was_long);
        if delta != 0 {
            for cp in &mut new.blocks[block + 1..] {
                cp.byte = cp.byte.checked_add_signed(delta)?;
                cp.long = cp.long.checked_add_signed(extra)?;
            }
        }
        Some(new)
    }

    pub(super) fn parse(
        text: &Rope,
        separator: u8,
        header: bool,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self, Issue> {
        if text.len_bytes() == 0 {
            return Err(Issue::Empty);
        }
        if text.len_bytes() >= u32::MAX as usize || !valid_separator(separator) {
            return Err(Issue::Limit);
        }
        let mut table = Table {
            fields: Vec::new(),
            blocks: Vec::new(),
            long: Vec::new(),
            rows: vec![0],
            columns: 0,
            separator,
            header,
        };
        let mut state = State::Start;
        let mut cr = false;
        let mut offset = 0;
        let mut start = 0;
        for chunk in text.chunks() {
            if cancelled() {
                return Err(Issue::Cancelled);
            }
            for &b in chunk.as_bytes() {
                offset += 1;
                if cr {
                    cr = false;
                    if b == b'\n' {
                        *table.fields.last_mut().unwrap() |= CRLF;
                        start = offset;
                        continue;
                    }
                }
                if state == State::Quoted {
                    if b == b'"' {
                        state = State::AfterQuote;
                    }
                    continue;
                }
                if b == separator || matches!(b, b'\r' | b'\n') {
                    cr = b == b'\r';
                    table.push(start, offset - 1, b != separator)?;
                    start = offset;
                    state = State::Start;
                } else if b == b'"' && state != State::Text {
                    state = State::Quoted;
                } else if state == State::AfterQuote || b == b'"' {
                    return Err(Issue::Invalid(offset - 1));
                } else {
                    state = State::Text;
                }
            }
        }
        if state == State::Quoted {
            return Err(Issue::Invalid(offset));
        }
        if table.rows.last().copied().unwrap() as usize != table.fields.len()
            || state != State::Start
        {
            table.push(start, offset, true)?;
        }
        table.fields.shrink_to_fit();
        table.rows.shrink_to_fit();
        table.long.shrink_to_fit();
        table.blocks.shrink_to_fit();
        Ok(table)
    }

    fn push(&mut self, start: usize, end: usize, record_end: bool) -> Result<(), Issue> {
        let count = self.fields.len() + 1 - *self.rows.last().unwrap() as usize;
        if self.fields.len() == MAX_FIELDS || count > MAX_COLUMNS {
            return Err(Issue::Limit);
        }
        if self.fields.len().is_multiple_of(BLOCK) {
            self.blocks.push(Checkpoint {
                byte: start as u32,
                long: self.long.len() as u32,
            });
        }
        let len = end - start;
        if len >= LONG as usize {
            self.long.push(len as u32);
            self.fields.push(LONG);
        } else {
            self.fields.push(len as u8);
        }
        if record_end {
            self.columns = self.columns.max(count);
            self.rows.push(self.fields.len() as u32);
        }
        Ok(())
    }

    pub fn rows(&self) -> usize {
        self.rows.len() - 1
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn width(&self, row: usize) -> usize {
        self.rows
            .get(row..=row.saturating_add(1))
            .map_or(0, |p| (p[1] - p[0]) as usize)
    }

    #[inline]
    fn advance(&self, cursor: &mut Checkpoint, code: u8) -> Range<usize> {
        let start = cursor.byte;
        let len = code & LONG;
        let bytes = if len == LONG {
            cursor.long += 1;
            self.long[cursor.long as usize - 1]
        } else {
            u32::from(len)
        };
        let end = start + bytes;
        cursor.byte = end + 1 + u32::from(code & CRLF != 0);
        start as usize..end as usize
    }

    pub fn range(&self, cell: Cell) -> Option<Range<usize>> {
        if cell.col >= self.width(cell.row) {
            return None;
        }
        let ix = self.rows[cell.row] as usize + cell.col;
        let block = ix / BLOCK;
        let mut cursor = self.blocks[block];
        for &code in &self.fields[block * BLOCK..ix] {
            self.advance(&mut cursor, code);
        }
        Some(self.advance(&mut cursor, self.fields[ix]))
    }

    pub fn locate(&self, byte: usize) -> Cell {
        let block = self.blocks.partition_point(|p| p.byte as usize <= byte) - 1;
        let mut cursor = self.blocks[block];
        let mut ix = block * BLOCK;
        while ix + 1 < self.fields.len() {
            self.advance(&mut cursor, self.fields[ix]);
            if cursor.byte as usize > byte {
                break;
            }
            ix += 1;
        }
        let row = self.rows.partition_point(|&i| i as usize <= ix) - 1;
        Cell {
            row,
            col: ix - self.rows[row] as usize,
        }
    }

    pub(super) fn storage_bytes(&self) -> usize {
        self.fields.capacity()
            + self.blocks.capacity() * size_of::<Checkpoint>()
            + (self.long.capacity() + self.rows.capacity()) * size_of::<u32>()
    }
}

pub fn valid_separator(c: u8) -> bool {
    (c.is_ascii_graphic() || c == b'\t' || c == b' ') && c != b'"'
}

pub(super) fn decode(raw: &str) -> String {
    if let Some(s) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        s.replace("\"\"", "\"")
    } else {
        raw.to_owned()
    }
}

pub(crate) fn encode(value: &str, separator: u8, quoted: bool) -> String {
    if quoted || value.as_bytes().contains(&separator) || value.contains(['"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet_core::Change;

    #[test]
    fn patches_match_full_parse_across_checkpoints() {
        let unit = format!("x,{},\"a,b\",123\r\n", "大".repeat(57));
        let source = Rope::from_str(&unit.repeat(35));
        let grid = Table::parse(&source, b',', true, &|| false).unwrap();
        let prior = Snapshot {
            source: source.clone(),
            model: Model::Grid(grid.clone()),
        };
        for row in [0, 7, 8, 16, 34] {
            for col in 0..4 {
                for value in [
                    "ab".to_owned(),
                    "é".repeat(84),
                    "a,b".into(),
                    "\"a\nline\"".into(),
                    String::new(),
                ] {
                    let r = grid.range(Cell { row, col }).unwrap();
                    let mut text = source.clone();
                    let c = text.byte_to_char(r.start);
                    text.remove(c..text.byte_to_char(r.end));
                    text.insert(c, &value);
                    let mut pending = Pending::default();
                    pending.record(
                        &text,
                        source.len_lines(),
                        &[Change {
                            range: r,
                            inserted: value.len(),
                        }],
                    );
                    let changed = Table::update(&prior, &pending, &text, b',', true, &|| false);
                    if value.is_empty() || value == "a,b" {
                        assert!(changed.is_none());
                    } else {
                        assert_eq!(
                            changed.unwrap(),
                            Table::parse(&text, b',', true, &|| false).unwrap()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn empty_last_value_preserves_record_count() {
        for s in ["a\nb", "file", "a\rb\n"] {
            let text = Rope::from_str(s);
            let m = Model::Grid(Table::parse(&text, b',', false, &|| false).unwrap());
            let c = Cell {
                row: m.rows() - 1,
                col: 0,
            };
            let mut raw = s.to_owned();
            raw.replace_range(m.range(c).unwrap(), &m.replacement(&text, c, "").unwrap());
            let next = Table::parse(&Rope::from_str(&raw), b',', false, &|| false).unwrap();
            assert_eq!(next.rows(), m.rows());
        }
    }
}
