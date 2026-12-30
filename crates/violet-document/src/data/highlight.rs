//! Large JSON/JSONL source files need neither an AST nor one Span allocation
//! per token. Save the lexer state at each Rope chunk, color only the viewport.
use crate::{Document, Ink, Projection};
use std::ops::Range;
use std::sync::Arc;
use violet_core::Rope;

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    #[default]
    Plain,
    String,
    Escape,
    Slash,
    Line,
    Block,
    Star,
}

impl State {
    #[inline]
    fn next(&mut self, c: u8) -> Ink {
        use State::*;
        match (*self, c) {
            (String, b'"') => *self = Plain,
            (String, b'\\') => *self = Escape,
            (String | Escape, b'\r' | b'\n') => *self = Plain,
            (String | Escape, _) => *self = String,
            (Slash, b'/') => {
                *self = Line;
                return Ink::Comment;
            }
            (Slash, b'*') => {
                *self = Block;
                return Ink::Comment;
            }
            (Block | Star, b'*') => {
                *self = Star;
                return Ink::Comment;
            }
            (Star, b'/') => {
                *self = Plain;
                return Ink::Comment;
            }
            (Star | Block, _) => {
                *self = Block;
                return Ink::Comment;
            }
            (Line, b'\r' | b'\n') => {
                *self = Plain;
                return Ink::Normal;
            }
            (Line, _) => return Ink::Comment,
            (_, b'"') => *self = String,
            (_, b'/') => {
                *self = Slash;
                return Ink::Comment;
            }
            _ => {
                *self = Plain;
                return if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.') {
                    Ink::Number
                } else {
                    Ink::Normal
                };
            }
        }
        Ink::Literal
    }
}

pub(crate) struct JsonSource {
    text: Rope,
    chunks: Vec<(u32, State)>,
}

impl JsonSource {
    pub(super) fn lines(text: &Rope) -> Self {
        Self {
            text: text.clone(),
            chunks: Vec::new(),
        }
    }

    fn line_state(&self, old: usize, snapshot: Option<&super::Snapshot>) -> State {
        if old == 0 || self.text.get_byte(old - 1) == Some(b'\n') {
            return State::Plain;
        }
        let Some(super::Snapshot {
            model: super::Model::Timeline(trace),
            ..
        }) = snapshot
        else {
            return State::Plain;
        };
        let (start, literal) = trace.source_anchor(old);
        if literal {
            let n = self
                .text
                .byte_slice(start..old)
                .bytes_at(old - start)
                .reversed()
                .take_while(|b| *b == b'\\')
                .count();
            return if n % 2 == 1 {
                State::Escape
            } else {
                State::String
            };
        }
        let mut state = State::Plain;
        for chunk in self.text.byte_slice(start..old).chunks() {
            for &b in chunk.as_bytes() {
                state.next(b);
            }
        }
        state
    }

    pub(super) fn scan(text: &Rope, cancelled: &impl Fn() -> bool) -> Document {
        let mut doc = Document::default();
        let mut chunks = Vec::with_capacity(text.len_bytes() / 960 + 1);
        let mut state = State::default();
        let mut offset = 0;
        let mut stack = Vec::new();
        let mut depth = 0;
        let mut line = 0;
        let mut folds = std::collections::BTreeMap::new();
        for chunk in text.chunks() {
            if cancelled() {
                return Document::default();
            }
            chunks.push((offset as u32, state));
            for &c in chunk.as_bytes() {
                line += usize::from(c == b'\n');
                if state.next(c) == Ink::Normal {
                    match c {
                        b'[' | b'{' => {
                            if depth < 128 {
                                stack.push(line);
                            }
                            depth += 1;
                        }
                        b']' | b'}' if depth > 0 => {
                            depth -= 1;
                            if depth < 128
                                && let Some(first) = stack.pop()
                                && line > first + 1
                                && folds.len() < 8192
                            {
                                folds.insert(first, line);
                            }
                        }
                        _ => {}
                    }
                }
            }
            offset += chunk.len();
        }
        doc.folds = Arc::new(folds);
        doc.json = Some(Box::new(Self {
            text: text.clone(),
            chunks,
        }));
        doc
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        self.chunks.capacity() * size_of::<(u32, State)>()
    }

    pub(crate) fn paint(
        &self,
        p: &mut Projection,
        raw: &str,
        range: Range<usize>,
        delta: isize,
        snapshot: Option<&super::Snapshot>,
    ) {
        let old = range.start.saturating_add_signed(-delta);
        let mut state = State::default();
        if self.chunks.is_empty() && old < self.text.len_bytes() {
            state = self.line_state(old, snapshot);
        } else if old < self.text.len_bytes() {
            let (chunk, start, ..) = self.text.chunk_at_byte(old);
            if let Ok(i) = self
                .chunks
                .binary_search_by_key(&(start as u32), |&(at, _)| at)
            {
                state = self.chunks[i].1;
                for &c in &chunk.as_bytes()[..old - start] {
                    state.next(c);
                }
            }
        }
        let (mut start, mut ink) = (0, Ink::Normal);
        for (i, &c) in raw.as_bytes().iter().enumerate() {
            let color = state.next(c);
            if ink != color && raw.is_char_boundary(i) {
                p.push_text(&raw[start..i], range.start + start, ink);
                ink = color;
                start = i;
            }
        }
        p.push_text(&raw[start..], range.start + start, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{Format, trajectory::Schema};

    #[test]
    fn jsonl_anchors_match_the_full_lexer_even_inside_escapes() {
        let schema: Schema = serde_json::from_str(
            r#"{
            "title":"test","records":["$"],"role":["role"],
            "parts":[{"path":"content","body":["text","$"]}]
        }"#,
        )
        .unwrap();
        let line = r#"  {"role":"user","key":"\\","content":[{"text":"A\\\"中👉\n\u0041\\\\"},{"text":"end"}],"meta":{"x":"value"}} "#;
        let input = format!(
            "{line}\r\n\n{{\"extra\":\"{x}\"}}\n{line}\n",
            x = "🪶\u{2028}".repeat(320)
        );
        let text = Rope::from_str(&input);
        let doc = Document::for_trajectory(Format::JsonLines, &text, &schema, None, true, || false);
        let lexer = doc.json.as_ref().unwrap();
        assert!(lexer.chunks.is_empty());
        let mut state = State::Plain;
        for (at, &byte) in input.as_bytes().iter().enumerate() {
            if input.is_char_boundary(at) {
                assert_eq!(lexer.line_state(at, doc.snapshot()), state, "at {at}");
            }
            state.next(byte);
        }
    }
}
