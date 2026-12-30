//! Bounded editing commands for source buffers. Use ordinary transactions so
//! every command, including a many-line edit, has a single undo boundary.
use std::{collections::BTreeSet, ops::Range};
use violet_core::{Buffer, Change, Edit, Rope, Selection, Transaction, line_range};

const MAX_LINES: usize = 16_384;
const MAX_INDENT: usize = 256;
const MAX_PREFIX: usize = 96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    Rust,
    Python,
    C,
    Shell,
    Json,
    JsonComments,
    Toml,
    Yaml,
    Tex,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineAction {
    Comment,
    Indent,
    Outdent,
}

impl Language {
    pub fn for_extension(ext: &str) -> Option<Self> {
        Some(match ext {
            "rust" | "rs" => Self::Rust,
            "python" | "py" => Self::Python,
            "c" | "h" | "cpp" | "cc" | "cxx" | "c++" | "hpp" => Self::C,
            "sh" | "bash" | "shell" => Self::Shell,
            "json" | "jsonl" | "ndjson" => Self::Json,
            "jsonc" => Self::JsonComments,
            "toml" => Self::Toml,
            "yaml" | "yml" => Self::Yaml,
            "latex" | "tex" => Self::Tex,
            _ => return None,
        })
    }

    fn marker(self) -> Option<&'static str> {
        match self {
            Self::Python | Self::Shell | Self::Toml | Self::Yaml => Some("#"),
            Self::C | Self::Rust | Self::JsonComments => Some("//"),
            Self::Tex => Some("%"),
            Self::Json => None,
        }
    }

    /// Use a local line's indentation first, then inspect a small neighbourhood.
    pub fn indent(self, text: &Rope, at: usize) -> &'static str {
        let n = text.byte_to_line(at);
        for i in (n.saturating_sub(12)..=n)
            .rev()
            .chain(n + 1..(n + 13).min(text.len_lines()))
        {
            let r = line_range(text, i);
            if r.is_empty() {
                continue;
            }
            let start = r.start;
            if text.byte(start) == b'\t' && self != Self::Yaml {
                return "\t";
            }
            let spaces = text
                .byte_slice(r)
                .bytes()
                .take(9)
                .take_while(|c| *c == b' ')
                .count();
            if spaces == 2 || spaces == 6 {
                return "  ";
            }
            // Four spaces may represent two levels. Keep looking for a
            // neighbouring line indented by two or six before defaulting.
        }
        if matches!(self, Self::Yaml | Self::Json | Self::JsonComments) {
            "  "
        } else {
            "    "
        }
    }

    pub fn lines(
        self,
        buf: &mut Buffer,
        sel: &mut Vec<Selection>,
        action: LineAction,
    ) -> Result<Vec<Change>, &'static str> {
        let t = buf.text();
        let mut rows = BTreeSet::new();
        for s in sel.iter() {
            let r = s.range();
            let first = t.byte_to_line(r.start);
            let end = t.byte_to_line(r.end);
            // A selection ending at column zero does not include that last line.
            let last = end - usize::from(end > first && r.end == t.line_to_byte(end));
            if last - first >= MAX_LINES || rows.len() + (last - first + 1) > MAX_LINES {
                return Err("Select fewer lines");
            }
            rows.extend(first..=last);
        }
        let marker = if action == LineAction::Comment {
            self.marker().ok_or("This format does not allow comments")?
        } else {
            ""
        };
        let unit = self.indent(t, sel.first().map_or(0, |s| s.head));
        let mut targets = Vec::with_capacity(rows.len());
        let mut uncomment = true;
        let mut common = usize::MAX;
        for line in rows {
            let r = line_range(t, line);
            let n = t
                .byte_slice(r.clone())
                .bytes()
                .take(MAX_INDENT)
                .take_while(|b| matches!(b, b' ' | b'\t'))
                .count();
            if n == r.len() && action == LineAction::Comment {
                continue;
            }
            let start = r.start + n;
            let commented = action == LineAction::Comment
                && t.byte_slice(start..r.end)
                    .bytes()
                    .take(marker.len())
                    .eq(marker.bytes());
            uncomment &= commented;
            common = common.min(n);
            targets.push((r, n));
        }
        let mut edits = vec![];
        let prefix = format!("{marker} ");
        for (r, n) in targets {
            let (range, replacement) = match action {
                LineAction::Comment if uncomment => {
                    let at = r.start + n;
                    let end = at + marker.len();
                    (
                        at..end + usize::from(end < r.end && t.byte(end) == b' '),
                        "",
                    )
                }
                LineAction::Comment => (r.start + common..r.start + common, prefix.as_str()),
                LineAction::Indent => (r.start..r.start, unit),
                LineAction::Outdent if n > 0 => {
                    let remove = if t.byte(r.start) == b'\t' {
                        1
                    } else {
                        t.byte_slice(r.clone())
                            .bytes()
                            .take(unit.len())
                            .take_while(|&b| b == b' ')
                            .count()
                    };
                    (r.start..r.start + remove, "")
                }
                _ => continue,
            };
            edits.push(Edit { range, replacement });
        }
        let mut restored = sel.clone();
        let changes = buf.apply(
            sel,
            Transaction {
                base_revision: buf.revision(),
                edits,
            },
        )?;
        for s in &mut restored {
            s.adjust(&changes);
        }
        *sel = restored;
        Ok(changes)
    }

    /// Preserve per-caret indentation and put the cursor between matching
    /// braces. In structured literals a colon alone does not open a block.
    pub fn enter(self, buf: &mut Buffer, sel: &mut Vec<Selection>) -> Option<Vec<Change>> {
        let t = buf.text();
        let mut ranges = sel.iter().map(|s| s.range()).collect::<Vec<_>>();
        ranges.sort_by_key(|r| r.start);
        ranges.dedup();
        if ranges.windows(2).any(|pair| pair[0].end > pair[1].start) {
            return None;
        }
        let newline = buf.newline();
        let mut strings = Vec::with_capacity(ranges.len());
        let mut retreat = Vec::with_capacity(ranges.len());
        for r in &ranges {
            let start = t.line_to_byte(t.byte_to_line(r.start));
            let indent = t
                .byte_slice(start..r.start)
                .chars()
                .take(MAX_INDENT)
                .take_while(|c| matches!(c, ' ' | '\t'))
                .collect::<String>();
            let left = r.start.checked_sub(1).map(|i| t.byte(i));
            let right = t.get_byte(r.end);
            let opened = matches!(left, Some(b'{' | b'[' | b'('));
            let block = left == Some(b':') && matches!(self, Self::Python | Self::Yaml);
            let extra = if opened || block {
                self.indent(t, r.start)
            } else {
                ""
            };
            let mut literal = format!("{newline}{indent}{extra}");
            let mut back = 0;
            if opened && left.and_then(closer) == right {
                back = newline.len() + indent.len();
                literal.push_str(newline);
                literal.push_str(&indent);
            }
            strings.push(literal);
            retreat.push(back);
        }
        let edits = ranges
            .into_iter()
            .zip(&strings)
            .map(|(range, s)| Edit {
                range,
                replacement: s.as_str(),
            })
            .collect();
        let changes = buf
            .apply(
                sel,
                Transaction {
                    base_revision: buf.revision(),
                    edits,
                },
            )
            .ok()?;
        for (s, back) in sel.iter_mut().zip(retreat) {
            *s = Selection::at(s.head - back);
        }
        Some(changes)
    }
}

fn closer(c: u8) -> Option<u8> {
    match c {
        b'(' => Some(b')'),
        b'[' => Some(b']'),
        b'{' => Some(b'}'),
        _ => None,
    }
}

/// Handle direct keystrokes only. Pasting, composition, and multiple cursors
/// keep the normal literal insertion path. A selection is surrounded in place.
pub fn pair(buf: &mut Buffer, sel: &mut Vec<Selection>, typed: u8) -> Option<Vec<Change>> {
    let [s] = sel.as_slice() else { return None };
    let s = *s;
    let r = s.range();
    let next = buf.text().get_byte(r.end);
    if r.is_empty() && matches!(typed, b')' | b']' | b'}') && next == Some(typed) {
        sel[0] = Selection::at(r.end + 1);
        return Some(Vec::new());
    }
    let close = closer(typed)?;
    if r.is_empty() && next.is_some_and(|c| !c.is_ascii_whitespace() && !b")]}:;,".contains(&c)) {
        return None;
    }
    if r.is_empty() {
        let changes = buf.replace(sel, &format!("{}{}", typed as char, close as char));
        sel[0] = Selection::at(r.start + 1);
        return Some(changes);
    }
    let left = (typed as char).to_string();
    let right = (close as char).to_string();
    let edits = vec![
        Edit {
            range: r.start..r.start,
            replacement: &left,
        },
        Edit {
            range: r.end..r.end,
            replacement: &right,
        },
    ];
    let changes = buf
        .apply(
            sel,
            Transaction {
                base_revision: buf.revision(),
                edits,
            },
        )
        .ok()?;
    *sel = vec![Selection {
        anchor: s.anchor + 1,
        head: s.head + 1,
    }];
    Some(changes)
}

pub fn erase_pair(buf: &mut Buffer, sel: &mut Vec<Selection>) -> Option<Vec<Change>> {
    let [s] = sel.as_slice() else { return None };
    let p = s.head;
    let t = buf.text();
    if s.anchor != p || p == 0 || p >= t.len_bytes() || closer(t.byte(p - 1)) != Some(t.byte(p)) {
        return None;
    }
    buf.apply(
        sel,
        Transaction {
            base_revision: buf.revision(),
            edits: vec![Edit {
                range: p - 1..p + 1,
                replacement: "",
            }],
        },
    )
    .ok()
}

fn identifier(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

pub fn identifier_at(t: &Rope, at: usize) -> Range<usize> {
    let before = t
        .byte_slice(..at)
        .chars_at(t.byte_to_char(at))
        .reversed()
        .take(MAX_PREFIX)
        .take_while(|c| identifier(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    let after = t
        .byte_slice(at..)
        .chars()
        .take(MAX_PREFIX)
        .take_while(|c| identifier(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    at - before..at + after
}

/// Bounded, on-demand local words. Never crawl a workspace or retain an index.
pub fn completions(t: &Rope, at: usize, query: &str, outline: &[(usize, String)]) -> Vec<String> {
    if query.len() > MAX_PREFIX * 4 {
        return Vec::new();
    }
    let around = t.byte_to_char(at);
    let mut seen = BTreeSet::new();
    let mut add = |s: &str| {
        if seen.len() < 128
            && s.len() <= MAX_PREFIX * 4
            && s.len() > query.len()
            && s.starts_with(query)
            && s.chars().next().is_some_and(|c| !c.is_numeric())
        {
            seen.insert(s.to_owned());
        }
    };
    for (_, s) in outline.iter().take(4096) {
        add(s)
    }
    let body = t
        .slice(around.saturating_sub(8192)..(around + 8192).min(t.len_chars()))
        .to_string();
    for word in body.split(|c: char| !identifier(c)) {
        add(word)
    }
    let mut out: Vec<_> = seen.into_iter().collect();
    out.sort_by_key(String::len);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Pending};

    #[test]
    fn lines_restore_reversed_selection_and_newlines() {
        let source = "  提示 = 1\r\n    step()\r\nlast()\r\n";
        let mut buf = Buffer::new(Rope::from_str(source));
        let before = Selection {
            anchor: buf.text().line_to_byte(2),
            head: 0,
        };
        let mut cursors = vec![before];
        for (command, want) in [
            (
                LineAction::Comment,
                "  # 提示 = 1\r\n  #   step()\r\nlast()\r\n",
            ),
            (LineAction::Comment, source),
            (
                LineAction::Indent,
                "    提示 = 1\r\n      step()\r\nlast()\r\n",
            ),
            (LineAction::Outdent, source),
        ] {
            Language::Python
                .lines(&mut buf, &mut cursors, command)
                .unwrap();
            assert_eq!(buf.text(), want);
            assert!(cursors[0].anchor > cursors[0].head);
        }
        for _ in 0..4 {
            buf.history(&mut cursors, false);
        }
        assert_eq!(cursors, [before]);
        assert_eq!(buf.text(), source);
        assert!(!buf.dirty());
        assert!(
            Language::Json
                .lines(&mut buf, &mut cursors, LineAction::Comment)
                .is_err()
        );
        assert!(!buf.dirty());
    }

    #[test]
    fn smart_enter_and_pair_edits_are_one_transaction() {
        let mut buf = Buffer::new(Rope::from_str("head\r\n\t名"));
        let end = buf.text().len_bytes();
        let mut sel = vec![Selection::at(end)];
        pair(&mut buf, &mut sel, b'{').unwrap();
        assert_eq!(sel, [Selection::at(end + 1)]);
        Language::Rust.enter(&mut buf, &mut sel).unwrap();
        assert_eq!(buf.text(), "head\r\n\t名{\r\n\t\t\r\n\t}");
        assert_eq!(sel[0].head, end + 5);
        buf.history(&mut sel, false);
        assert_eq!(buf.text(), "head\r\n\t名{}");
        erase_pair(&mut buf, &mut sel).unwrap();
        assert_eq!(buf.text(), "head\r\n\t名");
        buf.history(&mut sel, false);
        assert!(pair(&mut buf, &mut sel, b'}').unwrap().is_empty());
        assert_eq!(sel[0].head, end + 2);
        let mut buf = Buffer::new(Rope::from_str("abc 中文"));
        let old = Selection {
            anchor: 10,
            head: 4,
        };
        let mut sel = vec![old];
        pair(&mut buf, &mut sel, b'(').unwrap();
        assert_eq!(buf.text(), "abc (中文)");
        assert_eq!(sel[0].range(), 5..11);
        buf.history(&mut sel, false);
        assert_eq!(buf.text(), "abc 中文");
        assert_eq!(sel, [old]);
        let mut sel = vec![Selection::at(0), Selection::at(3)];
        assert!(pair(&mut buf, &mut sel, b'(').is_none());
        Language::Python.enter(&mut buf, &mut sel).unwrap();
        assert_eq!(buf.text(), "\nabc\n 中文");
    }

    #[test]
    fn outline_and_local_word_navigation_survive_reparse() {
        for (ext, src, want) in [
            ("rs", "struct Foo;\nfn run() {}\n", "Foo run"),
            (
                "py",
                "class Demo:\n    def train(self):\n        return 1\n",
                "Demo train",
            ),
            ("c", "int *read_file(void) { return 0; }", "read_file"),
            (
                "cpp",
                "namespace app {\nint compute() {return 1;}\n}",
                "app compute",
            ),
            ("sh", "build() { echo hello; }", "build"),
        ] {
            let doc = Document::code(ext, &Rope::from_str(src), None, || false);
            assert_eq!(
                doc.outline
                    .iter()
                    .map(|(_, s)| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                want,
                "{ext}"
            );
            assert!(doc.syntax_problem().is_none());
        }
        let mut b = Buffer::new(Rope::from_str(
            "def first():\n    return 1\n\ndef middle():\n    return 2\n\ndef last():\n    return 3\n",
        ));
        let original = Document::code("py", b.text(), None, || false);
        let mut sel = vec![Selection::at(b.text().line_to_byte(3) + 4)];
        let n = b.text().len_lines();
        let changes = b.replace(&mut sel, "x");
        let mut pending = Pending::default();
        pending.record(b.text(), n, &changes);
        let next = Document::code("py", b.text(), Some((&original, &pending)), || false);
        assert_eq!(
            next.outline,
            Document::code("py", b.text(), None, || false).outline
        );
        assert_eq!(next.outline[1].1, "xmiddle");
        assert!(
            Document::code("py", &Rope::from_str("def wrong(:\n"), None, || false)
                .syntax_problem()
                .is_some()
        );
        let text = Rope::from_str("名_代码 = 1\n名_");
        assert_eq!(text.byte_slice(identifier_at(&text, 3)), "名_代码");
        assert_eq!(
            completions(&text, text.len_bytes(), "名_", &[]),
            ["名_代码"]
        );
    }
}
