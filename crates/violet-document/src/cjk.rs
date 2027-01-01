//! A conservative extension for `**说明。**例如`. Work with literal asterisks
//! left over by the CommonMark parser. Never rewrite the input or shift offsets.
use super::LONG_LINE_BYTES;
use std::ops::Range;

#[derive(Default)]
pub(super) struct Strong {
    star: Option<usize>,
    open: Option<(usize, usize)>,
}

fn han(c: char) -> bool {
    matches!(c,'〇'|'\u{3400}'..='\u{4dbf}'|'\u{4e00}'..='\u{9fff}'|
        '\u{f900}'..='\u{faff}'|'\u{20000}'..='\u{323af}')
}

fn punctuation(c: char) -> bool {
    "。！？；：，、…—”’）》〉】」』〕〗".contains(c)
}

impl Strong {
    pub(super) fn leave(&mut self, depth: usize) {
        if self.open.is_some_and(|(_, level)| level > depth) {
            self.open = None;
        }
    }

    // Only the two adjacent literal star events from the original source
    // can form a delimiter. Code, math and standard emphasis own their tokens.
    pub(super) fn star(
        &mut self,
        s: &super::Input<'_>,
        r: &Range<usize>,
        depth: usize,
    ) -> Option<Range<usize>> {
        let previous = self.star.replace(r.start);
        let at = previous.filter(|at| at + 1 == r.start)?;
        let before = s.previous(at);
        let right = s.char_at(r.end)?;
        let mut slashes = 0;
        while at > slashes && s.byte(at - slashes - 1) == b'\\' {
            slashes += 1
        }
        if before == Some('*') || right == '*' || slashes % 2 != 0 {
            return None;
        }
        if let Some((start, level)) = self.open {
            if depth != level {
                return None;
            }
            if han(right) && before.is_some_and(punctuation) && at > start + 2 {
                self.open = None;
                if r.end - start <= LONG_LINE_BYTES && !s.slice(start..at).contains(['\n', '\r']) {
                    return Some(start..r.end);
                }
                return None;
            }
        }
        self.open = (!right.is_whitespace()).then_some((at, depth));
        None
    }
}

#[cfg(test)]
mod tests {
    use crate::{Document, Ink, Mode, Projection};
    use violet_core::Rope;

    fn read(s: &str) -> Projection {
        let text = Rope::from_str(s);
        Document::markdown(&text, || false).line(&text, 0, Mode::Reading, None, 0)
    }

    #[test]
    fn chinese_closers_preserve_editor_source_coordinates() {
        for punctuation in ["？", "。", "：", "！", "”", "）", "、", "，", "；", "】"] {
            let s = format!("前文**说明{punctuation}**接着写。");
            let text = Rope::from_str(&s);
            let doc = Document::markdown(&text, || false);
            let inner = format!("说明{punctuation}");
            for mode in [Mode::Reading, Mode::Live] {
                let p = doc.line(&text, 0, mode, None, 0);
                assert_eq!(p.text, format!("前文{inner}接着写。"));
                let bold = p.parts.iter().find(|p| p.ink == Ink::Strong).unwrap();
                assert_eq!(&s[bold.source.clone()], inner);
                assert_eq!(p.source(bold.visible.start + 3), bold.source.start + 3);
                assert_eq!(p.visible(bold.source.start + 3), bold.visible.start + 3);
            }
            assert_eq!(
                doc.line(&text, 0, Mode::Live, Some("前文**说".len()), 0)
                    .text,
                s
            );
            assert_eq!(doc.line(&text, 0, Mode::Source, None, 0).text, s);
        }
    }

    #[test]
    fn only_unclaimed_pairs_in_the_same_inline_scope_are_recovered() {
        for raw in [
            r"\**保留。**正文",
            r"\*\*保留。\*\*正文",
            "***保留。***正文",
            "** spaced。**正文",
            "**text!**word",
            "**中文。**word",
            "**未闭合。",
        ] {
            assert_eq!(read(raw).text, raw, "{raw}");
        }
        // Keep an already valid inner pair even next to an unmatched opener.
        assert_eq!(read("**一。**字**").text, "**一。字");
        assert_eq!(read("`**示例。**后文`").text, "**示例。**后文");
        assert_eq!(
            read("**甲。**乙，**丙？**丁 和 **常规**").text,
            "甲。乙，丙？丁 和 常规"
        );
        let p = read("**甲[乙](x.md)与`code`。**丁");
        assert_eq!(p.text, "甲乙与code。丁");
        assert!(p.parts.iter().any(|p| p.ink == Ink::Link));
        assert!(p.parts.iter().any(|p| p.ink == Ink::Code));
        let text = Rope::from_str(
            "**甲\n乙。**丙\n\n```text\n**代码。**示例\n```\n\n| 标题 | 注释 |\n|---|---|\n| **甲。**乙 | **丙？**丁 |\n| **甲 | 乙。**丙 |\n",
        );
        let d = Document::markdown(&text, || false);
        let line = |n| d.line(&text, n, Mode::Reading, None, 0);
        assert_eq!(line(0).text, "**甲");
        assert_eq!(line(1).text, "乙。**丙");
        assert_eq!(line(4).text, "**代码。**示例");
        assert_eq!(line(9).cells[0].1.text, "甲。乙");
        assert_eq!(line(9).cells[1].1.text, "丙？丁");
        assert_eq!(line(10).cells[0].1.text, "**甲");
        assert_eq!(line(10).cells[1].1.text, "乙。**丙");
    }
}
