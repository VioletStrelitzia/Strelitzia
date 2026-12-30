//! Keep syntax colours on an edited source line while the worker is parsing.
//! Ranges crossing only one edge of a replacement are ambiguous. Leave that
//! token uncoloured until the verified parse arrives.
use super::{Document, Pending, Rope, Span};
use std::ops::Range;
use violet_core::line_range;

struct Edit {
    old: Range<usize>,
    delta: isize,
}

impl Edit {
    fn new(doc: &Document, pending: &Pending, text: &Rope, line: usize) -> Option<Self> {
        if pending.single_line()? != line {
            return None;
        }
        let prior = &doc.syntax.as_ref()?.source;
        if line >= prior.len_lines() || prior.len_lines() != text.len_lines() {
            return None;
        }
        let (left, right) = pending.unchanged?;
        let end = prior.len_bytes().checked_sub(right)?;
        let new_end = text.len_bytes().checked_sub(right)?;
        let old_line = line_range(prior, line);
        let new_line = line_range(text, line);
        if old_line.start != new_line.start
            || left < old_line.start
            || end > old_line.end
            || new_end > new_line.end
            || left > end
            || left > new_end
        {
            return None;
        }
        Some(Self {
            old: left..end,
            delta: new_end as isize - end as isize,
        })
    }
    fn map(&self, span: &Span) -> Option<Span> {
        let r = &span.range;
        let range = if r.end <= self.old.start {
            r.clone()
        } else if r.start >= self.old.end {
            crate::shifted(r, self.delta)
        } else if r.start <= self.old.start && r.end >= self.old.end {
            r.start..r.end.checked_add_signed(self.delta)?
        } else {
            return None;
        };
        (!range.is_empty()).then_some(Span {
            range,
            ink: span.ink,
        })
    }
}

impl Document {
    pub(crate) fn pending_colors(
        &self,
        pending: &Pending,
        text: &Rope,
        line: usize,
        visible: &Range<usize>,
    ) -> Option<Vec<Span>> {
        let edit = Edit::new(self, pending, text, line)?;
        let old_start = visible.start.min(edit.old.start);
        let old_end = visible
            .end
            .saturating_add_signed(-edit.delta)
            .max(edit.old.end);
        let first = self
            .colors
            .partition_point(|span| span.range.end <= old_start);
        Some(
            self.colors[first..]
                .iter()
                .take_while(|s| s.range.start < old_end)
                .filter_map(|s| edit.map(s))
                .filter(|s| s.range.start < visible.end && s.range.end > visible.start)
                .collect(),
        )
    }

    /// Only a worker that has finished parsing may suppress a second paint.
    /// Include the outline, folds, diagnostics and colours on all other lines.
    pub fn matches_pending_code(&self, prior: &Self, pending: &Pending) -> bool {
        let (Some(syntax), Some(line)) = (self.syntax.as_ref(), pending.single_line()) else {
            return false;
        };
        let Some(edit) = Edit::new(prior, pending, &syntax.source, line) else {
            return false;
        };
        self.syntax_problem().is_none()
            && prior.syntax_problem().is_none()
            && self.folds == prior.folds
            && self.outline == prior.outline
            && prior
                .colors
                .iter()
                .filter_map(|s| edit.map(s))
                .eq(self.colors.iter().cloned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mode;
    use violet_core::{Buffer, Selection};

    #[test]
    fn typing_may_skip_only_matching_paints() {
        let before = Rope::from_str("// comment here\nfn sum() {\n  let v = \"温度\";\n}\n");
        let doc = Document::code("rs", &before, None, || false);
        let full = before.to_string();
        for (part, insert, same) in [
            ("comment", "中文🪶", true),
            ("温度", "A", true),
            ("sum", "other", false),
            ("let", "xxx", false),
            ("温度", "\"", false),
            ("comment", "a\nb", false),
        ] {
            let at = full.find(part).unwrap();
            let mut selection = vec![Selection {
                anchor: at,
                head: at + part.len(),
            }];
            let mut b = Buffer::new(before.clone());
            let changes = b.replace(&mut selection, insert);
            let mut pending = Pending::default();
            pending.record(b.text(), before.len_lines(), &changes);
            let updated = Document::code("rs", b.text(), Some((&doc, &pending)), || false);
            assert_eq!(
                updated.matches_pending_code(&doc, &pending),
                same,
                "{part} -> {insert}"
            );
            if same {
                for n in 0..b.text().len_lines() {
                    let provisional = doc.project(b.text(), n, Mode::Source, None, 0, &pending);
                    let parsed =
                        updated.project(b.text(), n, Mode::Source, None, 0, &Pending::default());
                    assert!(provisional.same_runs(&parsed));
                    assert_eq!(provisional.text, parsed.text);
                }
            }
        }
    }
}
