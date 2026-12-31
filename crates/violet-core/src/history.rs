//! Each transaction is still one undo step. Short edits need only the bytes
//! about to disappear, not a private path of Rope nodes for every keystroke.
use super::{Change, Edit, Range, Rope, Selection, apply_edits};
use std::mem;

const SMALL: usize = 24;

struct Bytes {
    data: [u8; SMALL],
    len: u8,
}

impl Bytes {
    fn copy(text: &Rope, range: Range<usize>) -> Self {
        let mut data = [0; SMALL];
        let mut len = 0;
        if !range.is_empty() {
            for chunk in text.byte_slice(range).chunks() {
                data[len..len + chunk.len()].copy_from_slice(chunk.as_bytes());
                len += chunk.len();
            }
        }
        Self {
            data,
            len: len as u8,
        }
    }
    fn as_str(&self) -> &str {
        std::str::from_utf8(&self.data[..self.len as usize]).expect("validated Rope slice")
    }
}

enum Selections {
    One(Selection),
    Other(Vec<Selection>),
}
impl Selections {
    fn exchange(&mut self, live: &mut Vec<Selection>) {
        match self {
            Self::One(saved) if live.len() == 1 => mem::swap(saved, &mut live[0]),
            Self::One(saved) => {
                let incoming = vec![*saved];
                *self = Self::Other(mem::replace(live, incoming));
            }
            Self::Other(saved) => mem::swap(saved, live),
        }
    }
}

enum Record {
    // The range describes the *current* side. Swapping the bytes reverses
    // the record, so the same operation implements redo, including deletions.
    Short {
        at: usize,
        current: u8,
        restore: Bytes,
    },
    Snapshot {
        text: Rope,
        changes: Box<[Change]>,
    },
}

pub(super) struct History {
    record: Record,
    selections: Selections,
    serial: u64,
    pub cost: usize,
}

impl History {
    pub fn capture(
        text: &Rope,
        serial: u64,
        sel: &[Selection],
        changes: &[Change],
        cost: usize,
    ) -> Self {
        let record = match changes {
            [c] if c.range.len() <= SMALL && c.inserted <= SMALL => Record::Short {
                at: c.range.start,
                current: c.inserted as u8,
                restore: Bytes::copy(text, c.range.clone()),
            },
            _ => Record::Snapshot {
                text: text.clone(),
                changes: changes.into(),
            },
        };
        let selections = match sel {
            [s] => Selections::One(*s),
            _ => Selections::Other(sel.to_vec()),
        };
        Self {
            record,
            serial,
            selections,
            cost,
        }
    }

    pub fn exchange(
        &mut self,
        text: &mut Rope,
        serial: &mut u64,
        sel: &mut Vec<Selection>,
        redo: bool,
    ) -> Vec<Change> {
        self.selections.exchange(sel);
        mem::swap(serial, &mut self.serial);
        match &mut self.record {
            Record::Short {
                at,
                current,
                restore,
            } => {
                let range = *at..*at + *current as usize;
                let replacement = restore.as_str();
                let next = Bytes::copy(text, range.clone());
                let change = Change {
                    range: range.clone(),
                    inserted: replacement.len(),
                };
                apply_edits(text, &[Edit { range, replacement }]);
                *current = restore.len;
                *restore = next;
                vec![change]
            }
            Record::Snapshot {
                text: saved,
                changes,
            } => {
                mem::swap(saved, text);
                if redo {
                    return changes.to_vec();
                }
                let mut delta = 0isize;
                changes
                    .iter()
                    .map(|c| {
                        let start = c.range.start.saturating_add_signed(delta);
                        delta += c.inserted as isize - c.range.len() as isize;
                        Change {
                            range: start..start + c.inserted,
                            inserted: c.range.len(),
                        }
                    })
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Buffer, Transaction};

    #[test]
    fn exchange_at_leaf_edges_preserves_text_selections_and_saved_serial() {
        let source = format!("{}\r\n", "🌱中e\u{301}".repeat(500));
        let mut b = Buffer::new(Rope::from_str(&source));
        let frozen = b.text().clone();
        let edge = frozen.chunks().next().unwrap().len();
        let at = frozen.byte_to_char(edge);
        let start = frozen.char_to_byte(at - 2);
        let end = frozen.char_to_byte(at + 2);
        let original = Selection {
            anchor: end,
            head: start,
        };
        let mut sel = vec![original];
        let replacement = "羽".repeat(SMALL / 3);
        let changes = b.replace(&mut sel, &replacement);
        assert!(matches!(
            b.undo.back().unwrap().record,
            Record::Short { .. }
        ));
        let mut changed = source.clone();
        changed.replace_range(start..end, &replacement);
        assert_eq!(b.text(), changed.as_str());
        b.mark_saved(b.serial());
        let moved = vec![Selection::at(0), Selection::at(b.text().len_bytes())];
        sel = moved.clone();
        for _ in 0..3 {
            let back = b.history(&mut sel, false);
            assert_eq!(
                back,
                [Change {
                    range: start..start + SMALL,
                    inserted: end - start
                }]
            );
            assert_eq!(b.text(), source.as_str());
            assert_eq!(sel, [original]);
            assert!(b.dirty());
            assert_eq!(b.history(&mut sel, true), changes);
            assert_eq!(b.text(), changed.as_str());
            assert_eq!(sel, moved);
            assert!(!b.dirty());
        }
        assert_eq!(frozen, source.as_str());
    }

    #[test]
    fn short_edits_and_large_transactions_interleave_without_losing_redo() {
        let mut b = Buffer::new(Rope::from_str("甲\r\n乙"));
        let mut sel = vec![Selection::at(3)];
        let mut versions = vec![b.text().to_string()];
        for value in ["🌱", "\n", &"x".repeat(SMALL + 1), "A"] {
            b.replace(&mut sel, value);
            versions.push(b.text().to_string());
        }
        assert!(versions[2].contains("🌱\r\n\r\n"));
        let tx = Transaction {
            base_revision: b.revision(),
            edits: vec![
                Edit {
                    range: 0..3,
                    replacement: "起",
                },
                Edit {
                    range: b.text().len_bytes() - 3..b.text().len_bytes(),
                    replacement: "终",
                },
            ],
        };
        let edit = Buffer::prepare(b.text(), tx).unwrap();
        b.commit(&mut sel, edit).unwrap();
        versions.push(b.text().to_string());
        sel = vec![Selection { anchor: 3, head: 0 }];
        b.replace(&mut sel, "");
        versions.push(b.text().to_string());
        let cost = b.history_bytes();
        for text in versions.iter().rev().skip(1) {
            assert!(!b.history(&mut sel, false).is_empty());
            assert_eq!(b.text(), text.as_str());
            assert_eq!(b.history_bytes(), cost);
        }
        assert!(!b.dirty());
        for text in versions.iter().skip(1) {
            assert!(!b.history(&mut sel, true).is_empty());
            assert_eq!(b.text(), text.as_str());
        }
        b.history(&mut sel, false);
        b.replace(&mut sel, "替");
        assert!(!b.can_redo());
        assert!(b.history(&mut sel, true).is_empty());
        assert_eq!(b.text().char(0), '替');
    }

    #[test]
    fn history_limit_does_not_merge_keystrokes_or_reuse_stale_edits() {
        let mut b = Buffer::new(Rope::new());
        let mut sel = vec![Selection::at(0)];
        for _ in 0..2050 {
            b.replace(&mut sel, "文");
        }
        let old = Buffer::prepare(
            b.text(),
            Transaction {
                base_revision: b.revision(),
                edits: vec![Edit {
                    range: 0..0,
                    replacement: "x",
                }],
            },
        )
        .unwrap();
        for _ in 0..2048 {
            assert_eq!(b.history(&mut sel, false).len(), 1);
        }
        assert_eq!(b.text(), "文文");
        assert!(!b.can_undo());
        for _ in 0..2048 {
            assert_eq!(b.history(&mut sel, true).len(), 1);
        }
        assert_eq!(b.text().len_chars(), 2050);
        assert!(!b.accepts(&old));
    }
}
