//! Shared text, selection and undo state.
pub mod find;
pub use ropey::{Rope, RopeBuilder, RopeSlice, iter::Chunks};
use std::{borrow::Cow, collections::VecDeque, ops::Range};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}
impl Selection {
    pub fn at(byte: usize) -> Self {
        Self {
            anchor: byte,
            head: byte,
        }
    }
    pub fn range(self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    pub fn adjust(&mut self, changes: &[Change]) {
        self.anchor = translate(self.anchor, changes);
        self.head = translate(self.head, changes);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub range: Range<usize>,
    pub inserted: usize,
}
pub fn translate(byte: usize, changes: &[Change]) -> usize {
    let mut delta = 0isize;
    for change in changes {
        if byte < change.range.start {
            break;
        }
        if byte < change.range.end {
            return change.range.start.saturating_add_signed(delta) + change.inserted;
        }
        delta += change.inserted as isize - change.range.len() as isize;
    }
    byte.saturating_add_signed(delta)
}

pub fn boundary(text: &Rope, b: usize) -> usize {
    text.char_to_byte(text.byte_to_char(b.min(text.len_bytes())))
}
pub fn to_utf16(text: &Rope, b: usize) -> usize {
    text.char_to_utf16_cu(text.byte_to_char(b.min(text.len_bytes())))
}
pub fn from_utf16(text: &Rope, u: usize) -> usize {
    text.char_to_byte(text.utf16_cu_to_char(u.min(text.len_utf16_cu())))
}
pub fn bracket_pair(text: &Rope, caret: usize) -> Option<[usize; 2]> {
    // Keep the work bounded for incomplete expressions in very large files.
    let mirrors = b"()[]{}";
    for start in [caret, caret.saturating_sub(1)] {
        let Some(i) = text
            .get_byte(start)
            .and_then(|c| mirrors.iter().position(|v| *v == c))
        else {
            continue;
        };
        let mut level = 0;
        let mut pos = start;
        let mut chunks = text.chunks_at_byte(start).0;
        let forward = i % 2 == 0;
        let (_, base, ..) = text.chunk_at_byte(start);
        let mut first = true;
        let mut visit = |c: u8, pos: usize| {
            if c == mirrors[i] {
                level += 1
            } else if c == mirrors[i ^ 1] {
                level -= 1;
                return level == 0 && pos != start;
            }
            false
        };
        if forward {
            for chunk in chunks {
                let skip = if first { start - base } else { 0 };
                first = false;
                for &b in &chunk.as_bytes()[skip..] {
                    if visit(b, pos) {
                        return Some([start, pos]);
                    }
                    pos += 1;
                    if pos - start > 32768 {
                        return None;
                    }
                }
            }
        } else {
            let _ = chunks.next();
            while let Some(chunk) = chunks.prev() {
                let end = if first { start - base + 1 } else { chunk.len() };
                first = false;
                for &b in chunk.as_bytes()[..end].iter().rev() {
                    if visit(b, pos) {
                        return Some([pos, start]);
                    }
                    if pos == 0 || start - pos > 32768 {
                        return None;
                    }
                    pos -= 1;
                }
            }
        }
    }
    None
}
pub fn line_range(text: &Rope, line: usize) -> Range<usize> {
    let line = line.min(text.len_lines() - 1);
    let start = text.line_to_byte(line);
    let mut end = text.line_to_byte(line + 1);
    while end > start && matches!(text.byte(end - 1), b'\n' | b'\r') {
        end -= 1;
    }
    start..end
}
pub fn grapheme(text: &Rope, byte: usize, forward: bool) -> usize {
    let b = boundary(text, byte);
    let end = if forward { text.len_bytes() } else { 0 };
    if b == end {
        return b;
    }
    let mut cur = GraphemeCursor::new(b, text.len_bytes(), true);
    let (mut chunk, mut start, ..) = text.chunk_at_byte(if forward { b } else { b - 1 });
    loop {
        match if forward {
            cur.next_boundary(chunk, start)
        } else {
            cur.prev_boundary(chunk, start)
        } {
            Ok(found) => return found.unwrap_or(end),
            Err(GraphemeIncomplete::PreContext(at)) if at > 0 => {
                let (pre, base, ..) = text.chunk_at_byte(at - 1);
                cur.provide_context(&pre[..at - base], base);
            }
            Err(GraphemeIncomplete::NextChunk) if start + chunk.len() < text.len_bytes() => {
                (chunk, start, ..) = text.chunk_at_byte(start + chunk.len());
            }
            Err(GraphemeIncomplete::PrevChunk) if start > 0 => {
                (chunk, start, ..) = text.chunk_at_byte(start - 1);
            }
            _ => return end,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Edit<'a> {
    pub range: Range<usize>,
    pub replacement: &'a str,
}
pub struct Transaction<'a> {
    pub base_revision: u64,
    pub edits: Vec<Edit<'a>>,
}
const EDIT_OVERHEAD: usize = 128;

fn apply_edits(text: &mut Rope, edits: &[Edit<'_>]) {
    // Rebuild only for dense batches where the original fits the per-edit
    // history allowance. Sparse edits keep sharing untouched Rope nodes.
    if edits.len() < 32 || text.len_bytes() > edits.len() * EDIT_OVERHEAD {
        for edit in edits.iter().rev() {
            let pos = text.byte_to_char(edit.range.start);
            text.remove(pos..text.byte_to_char(edit.range.end));
            text.insert(pos, edit.replacement);
        }
        return;
    }

    let mut builder = RopeBuilder::new();
    let mut cursor = 0;
    for edit in edits {
        for chunk in text.byte_slice(cursor..edit.range.start).chunks() {
            builder.append(chunk);
        }
        builder.append(edit.replacement);
        cursor = edit.range.end;
    }
    for chunk in text.byte_slice(cursor..).chunks() {
        builder.append(chunk);
    }
    *text = builder.finish();
}

pub struct Prepared {
    before: Rope,
    after: Rope,
    revision: u64,
    changes: Vec<Change>,
    cost: usize,
}
fn validate_batch(text: &Rope, tx: &Transaction<'_>) -> Result<(Vec<Change>, usize), &'static str> {
    let mut end = 0;
    let mut cost = 0;
    let mut changes = Vec::with_capacity(tx.edits.len());
    for e in &tx.edits {
        if e.range.start < end
            || e.range.end < e.range.start
            || boundary(text, e.range.start) != e.range.start
            || boundary(text, e.range.end) != e.range.end
        {
            return Err("invalid edit range");
        }
        end = e.range.end;
        cost += e.range.len() + e.replacement.len() + EDIT_OVERHEAD;
        changes.push(Change {
            range: e.range.clone(),
            inserted: e.replacement.len(),
        });
    }
    if changes.is_empty()
        || tx
            .edits
            .iter()
            .all(|e| e.range.is_empty() && e.replacement.is_empty())
    {
        changes.clear();
    }
    Ok((changes, cost))
}

struct State {
    text: Rope,
    serial: u64,
    selections: Vec<Selection>,
}
struct History {
    state: State,
    changes: Vec<Change>,
    cost: usize,
}
pub struct Buffer {
    text: Rope,
    revision: u64,
    serial: u64,
    saved: Option<u64>,
    undo: VecDeque<History>,
    redo: Vec<History>,
    cost: usize,
    pub crlf: bool,
}
impl Buffer {
    pub fn new(text: Rope) -> Self {
        let crlf = text.len_lines() > 1
            && text
                .line(0)
                .chunks()
                .last()
                .is_some_and(|c| c.ends_with("\r\n"));
        Self {
            text,
            revision: 0,
            serial: 0,
            saved: Some(0),
            undo: VecDeque::new(),
            redo: vec![],
            cost: 0,
            crlf,
        }
    }
    pub fn text(&self) -> &Rope {
        &self.text
    }
    /// Line terminator used for new lines inserted by editing commands.
    pub fn newline(&self) -> &'static str {
        if self.crlf { "\r\n" } else { "\n" }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn serial(&self) -> u64 {
        self.serial
    }
    /// Logical edit cost, including redo. Shared Rope nodes are not re-counted.
    pub fn history_bytes(&self) -> usize {
        self.cost + self.redo.iter().map(|h| h.cost).sum::<usize>()
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.serial)
    }
    pub fn mark_saved(&mut self, serial: u64) {
        self.saved = Some(serial)
    }
    pub fn recovered(&mut self) {
        self.saved = None
    }
    fn state(&self, selections: &[Selection]) -> State {
        State {
            text: self.text.clone(),
            serial: self.serial,
            selections: selections.to_vec(),
        }
    }
    pub fn replace(&mut self, sel: &mut Vec<Selection>, value: &str) -> Vec<Change> {
        let value = if !value.contains('\n') {
            Cow::Borrowed(value)
        } else if self.crlf {
            Cow::Owned(value.replace("\r\n", "\n").replace('\n', "\r\n"))
        } else {
            Cow::Owned(value.replace("\r\n", "\n"))
        };
        let mut ranges = sel.iter().map(|s| s.range()).collect::<Vec<_>>();
        ranges.sort_by_key(|r| r.start);
        let mut edits: Vec<Edit> = vec![];
        for range in ranges {
            if let Some(last) = edits.last_mut()
                && (range.start < last.range.end || range == last.range)
            {
                last.range.end = last.range.end.max(range.end);
                continue;
            }
            edits.push(Edit {
                range,
                replacement: &value,
            });
        }
        self.apply(
            sel,
            Transaction {
                base_revision: self.revision,
                edits,
            },
        )
        .unwrap_or_default()
    }
    pub fn apply(
        &mut self,
        sel: &mut Vec<Selection>,
        tx: Transaction<'_>,
    ) -> Result<Vec<Change>, &'static str> {
        if self.revision != tx.base_revision {
            return Err("stale revision");
        }
        let (changes, cost) = validate_batch(&self.text, &tx)?;
        if changes.is_empty() {
            return Ok(changes);
        }
        self.record_history(sel, &changes, cost);
        apply_edits(&mut self.text, &tx.edits);
        self.advance();
        Ok(Self::result_selections(sel, changes))
    }
    fn record_history(&mut self, sel: &[Selection], changes: &[Change], cost: usize) {
        self.redo.clear();
        self.undo.push_back(History {
            state: self.state(sel),
            changes: changes.to_vec(),
            cost,
        });
        self.cost += cost;
        while self.undo.len() > 1 && (self.cost > 16 * 1024 * 1024 || self.undo.len() > 2048) {
            self.cost -= self.undo.pop_front().unwrap().cost;
        }
    }
    fn advance(&mut self) {
        self.revision += 1;
        self.serial = self.revision;
    }
    /// Build a copy-on-write result off the UI thread. No undo stack is touched.
    pub fn prepare(text: &Rope, tx: Transaction<'_>) -> Result<Prepared, &'static str> {
        let (changes, cost) = validate_batch(text, &tx)?;
        let mut after = text.clone();
        apply_edits(&mut after, &tx.edits);
        Ok(Prepared {
            before: text.clone(),
            revision: tx.base_revision,
            after,
            changes,
            cost,
        })
    }
    pub fn accepts(&self, edit: &Prepared) -> bool {
        self.revision == edit.revision && self.text.is_instance(&edit.before)
    }
    pub fn commit(
        &mut self,
        sel: &mut Vec<Selection>,
        edit: Prepared,
    ) -> Result<Vec<Change>, &'static str> {
        if !self.accepts(&edit) {
            return Err("stale revision");
        }
        if edit.changes.is_empty() {
            return Ok(vec![]);
        }
        self.record_history(sel, &edit.changes, edit.cost);
        self.text = edit.after;
        self.advance();
        Ok(Self::result_selections(sel, edit.changes))
    }
    fn result_selections(sel: &mut Vec<Selection>, changes: Vec<Change>) -> Vec<Change> {
        let mut delta = 0isize;
        *sel = changes
            .iter()
            .map(|c| {
                delta += c.inserted as isize - c.range.len() as isize;
                Selection::at(c.range.end.saturating_add_signed(delta))
            })
            .collect();
        changes
    }
    pub fn history(&mut self, sel: &mut Vec<Selection>, redo: bool) -> Vec<Change> {
        let Some(h) = (if redo {
            self.redo.pop()
        } else {
            self.undo.pop_back()
        }) else {
            return vec![];
        };
        let mut delta = 0isize;
        let reverse = h
            .changes
            .iter()
            .map(|c| {
                let start = c.range.start.saturating_add_signed(delta);
                delta += c.inserted as isize - c.range.len() as isize;
                Change {
                    range: start..start + c.inserted,
                    inserted: c.range.len(),
                }
            })
            .collect();
        let old = History {
            state: self.state(sel),
            changes: h.changes.clone(),
            cost: h.cost,
        };
        if redo {
            self.cost += h.cost;
            self.undo.push_back(old)
        } else {
            self.cost -= h.cost;
            self.redo.push(old)
        }
        self.text = h.state.text;
        self.serial = h.state.serial;
        *sel = h.state.selections;
        self.revision += 1;
        if redo { h.changes } else { reverse }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_brackets() {
        let s = format!("中[{}[x]]", " ".repeat(3000));
        let t = Rope::from_str(&s);
        assert_eq!(bracket_pair(&t, 3), Some([3, s.len() - 1]));
        assert_eq!(bracket_pair(&t, s.len()), Some([3, s.len() - 1]));
    }
    #[test]
    fn offset_and_motion() {
        let text = Rope::from_str("中👩‍💻e\u{301}\r\nα");
        let mut b = 0;
        for unit in ["中", "👩‍💻", "e\u{301}", "\r\n", "α"] {
            let next = grapheme(&text, b, true);
            assert_eq!(next, b + unit.len());
            assert_eq!(grapheme(&text, next, false), b);
            assert_eq!(from_utf16(&text, to_utf16(&text, next)), next);
            b = next;
        }
    }
    #[test]
    fn atomic_and_history() {
        let mut b = Buffer::new(Rope::from_str("a你b"));
        let mut s = vec![Selection::at(1), Selection::at(4)];
        let tx = Transaction {
            base_revision: 0,
            edits: vec![
                Edit {
                    range: 0..1,
                    replacement: "yo",
                },
                Edit {
                    range: 2..3,
                    replacement: "",
                },
            ],
        };
        assert!(b.apply(&mut s, tx).is_err());
        assert!(!b.dirty());
        let changes = b.replace(&mut s, "好");
        assert_eq!(b.text(), "a好你好b");
        assert_eq!(translate(5, &changes), 11);
        b.mark_saved(b.serial());
        let inverse = b.history(&mut s, false);
        assert_eq!(translate(11, &inverse), 5);
        assert!(b.dirty());
        b.history(&mut s, true);
        assert!(!b.dirty());
        assert_eq!(b.text(), "a好你好b");
    }
    #[test]
    fn dense_edits_preserve_gaps_and_undo_as_one_change() {
        let input = format!("{}尾", "甲甲乙\r\n".repeat(128));
        let mut buffer = Buffer::new(Rope::from_str(&input));
        let mut selection = vec![Selection::at(0)];
        let edits = find::search(buffer.text(), "甲", Default::default(), || false)
            .unwrap()
            .into_iter()
            .enumerate()
            .map(|(i, range)| Edit {
                range,
                replacement: if i % 2 == 0 { "" } else { "A" },
            })
            .collect();
        buffer
            .apply(
                &mut selection,
                Transaction {
                    base_revision: 0,
                    edits,
                },
            )
            .unwrap();
        let expected = input.replace("甲甲", "A");
        assert_eq!(buffer.text(), expected.as_str());
        buffer.history(&mut selection, false);
        assert_eq!(buffer.text(), input.as_str());
        assert_eq!(selection, [Selection::at(0)]);
        buffer.history(&mut selection, true);
        assert_eq!(buffer.text(), expected.as_str());
    }
    #[test]
    fn repeated_and_colliding_leaves_are_independently_editable() {
        // Similar records deliberately have identical prefixes, middles and
        // suffixes. A cache candidate is never evidence of source equality.
        let mut raw = String::new();
        for i in 0..800 {
            raw.push_str(&"same".repeat(42));
            raw.push_str(&format!("{:03}", i % 13));
            raw.push_str(&"aaaa".repeat(196));
            raw.push_str("中🪶\r\n");
        }
        let mut buf = Buffer::new(Rope::from_str(&raw));
        let before = buf.text().clone();
        assert_eq!(before, raw.as_str());
        for n in [0, 1, 47, 134, 323, 798] {
            let pos = buf.text().line_to_byte(n) + 169;
            let mut sel = vec![Selection::at(pos)];
            buf.replace(&mut sel, "新");
            let mut expected = raw.clone();
            expected.insert(pos, '新');
            assert_eq!(buf.text(), expected.as_str());
            buf.history(&mut sel, false);
            assert_eq!(buf.text(), raw.as_str());
            assert_eq!(before, raw.as_str());
        }
        let text = "aaaaaaaaaaaaaaaa".repeat(32768);
        let mut body = Rope::from_str(&text);
        let original = body.clone();
        for pos in [0, 1000, 8000, 200000, 520000] {
            body.insert(pos, "b");
            assert_eq!(body.byte(pos), b'b');
            body.remove(pos..pos + 1);
            assert_eq!(body, original);
        }
    }

    #[test]
    fn preserves_mixed_endings() {
        let mut b = Buffer::new(Rope::from_str("a\r\nb\nc"));
        b.replace(&mut vec![Selection::at(1)], "\n");
        assert_eq!(b.text(), "a\r\n\r\nb\nc");
    }
}
