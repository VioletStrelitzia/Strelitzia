//! Reuse the current Markdown input leaf when events move to a nearby line.
//! Out-of-order events and long jumps use the Rope's authoritative index.
use violet_core::{Rope, flat_line_start};

#[derive(Default)]
pub(super) struct SourceLines {
    line: usize,
    start: usize,
    end: usize,
    #[cfg(feature = "md-native")]
    pub physical: Option<violet_markdown_native::PhysicalLines>,
}

impl SourceLines {
    /// Locate a byte of an event in the same snapshot as `source`.
    #[inline]
    pub(super) fn at(
        &mut self,
        rope: &Rope,
        source: &super::Input<'_>,
        byte: usize,
    ) -> (usize, usize, usize) {
        debug_assert_eq!(source.len(), rope.len_bytes());
        debug_assert!(byte < source.len());
        if byte >= self.start && byte < self.end {
            return (self.line, self.start, self.end);
        }

        #[cfg(feature = "md-native")]
        if let Some(lines) = &self.physical
            && let Some(hit) = lines.at(byte, self.line)
        {
            (self.line, self.start, self.end) = hit;
            return hit;
        }
        self.lookup(rope, source, byte)
    }

    fn lookup(
        &mut self,
        rope: &Rope,
        source: &super::Input<'_>,
        byte: usize,
    ) -> (usize, usize, usize) {
        // Most marks follow on the next line, sometimes after a blank line.
        // Cap both work and lookahead so a large code fence is cheap to skip.
        const LOOKAHEAD: usize = 1024;
        if byte >= self.end && byte - self.end < LOOKAHEAD {
            for _ in 0..4 {
                self.line += usize::from(self.end != 0);
                self.start = self.end;
                let tail = source.tail(self.start);
                let sample = &tail[..tail.floor_char_boundary(LOOKAHEAD)];
                let len = flat_line_start(sample, 1);
                // The cut might split CRLF. Never infer a line boundary there.
                if len == sample.len() && self.start + len < source.len() {
                    break;
                }
                self.end = self.start + len;
                if byte < self.end {
                    return (self.line, self.start, self.end);
                }
            }
        }
        self.line = rope.byte_to_line(byte);
        self.start = rope.line_to_byte(self.line);
        self.end = rope.line_to_byte(self.line + 1);
        (self.line, self.start, self.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_offsets_agree_with_rope_when_moving_in_both_directions() {
        for s in [
            "首行\r\n**末行。**示例".to_owned(),
            "a\r\nb\rc\nd\u{b}e\u{c}f\u{85}g\u{2028}😃\u{2029}末".repeat(5),
            format!(
                "{}\r\n{}\n{}😃\r\n最后",
                "x".repeat(1023),
                "\n".repeat(1200),
                "甲".repeat(700)
            ),
        ] {
            let rope = Rope::from_str(&s);
            let mut scan = SourceLines::default();
            let input = crate::Input::new(&rope);
            let order = (0..s.len())
                .step_by(37)
                .chain((0..s.len()).rev().step_by(23))
                .chain(0..s.len());
            for b in order {
                let n = rope.byte_to_line(b);
                let expect = (n, rope.line_to_byte(n), rope.line_to_byte(n + 1));
                assert_eq!(scan.at(&rope, &input, b), expect, "byte {b}");
            }
        }
    }
}
