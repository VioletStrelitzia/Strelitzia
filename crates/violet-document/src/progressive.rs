use super::*;
pub(super) struct FenceJob {
    pub lines: Range<usize>,
    pub content: Range<usize>,
    pub offset: usize,
    pub language: Box<str>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Visible,
    Semantics,
    Highlight,
}

pub(super) struct Progress<'a> {
    pub visible: Range<usize>,
    pub emit: Option<&'a mut dyn FnMut(Stage, Document)>,
    pub sent: bool,
    pub jobs: Vec<FenceJob>,
    #[cfg(feature = "md-native")]
    pub references: Option<Arc<violet_markdown_native::Definitions>>,
}
impl Progress<'_> {
    pub fn publish(&mut self, d: &Document, stage: Stage) {
        if let Some(send) = &mut self.emit {
            send(stage, d.share_markdown());
            self.sent = true;
        }
    }
    pub fn highlight(
        &mut self,
        d: &mut Document,
        t: &Rope,
        stop: &impl Fn() -> bool,
        stats: &mut ParseStats,
    ) {
        if self.jobs.is_empty() {
            return;
        }
        self.publish(d, Stage::Semantics);
        let mut active = Vec::new();
        let mut prefetch = Vec::new();
        for j in self.jobs.drain(..) {
            if self.visible.start < j.lines.end && self.visible.end > j.lines.start {
                active.push(j)
            } else {
                prefetch.push(j)
            }
        }
        for (range, jobs) in [active, prefetch].into_iter().enumerate() {
            if range == 1 && !jobs.is_empty() && !d.fences.is_empty() {
                self.publish(d, Stage::Highlight);
            }
            for j in jobs {
                if stop() {
                    return;
                }
                let s: Cow<'_, str> = t.byte_slice(j.content).into();
                if let Some(spans) =
                    syntax::fences::paint(&j.language, &s, stop, &mut stats.highlighted_bytes)
                    && !spans.is_empty()
                {
                    Arc::make_mut(&mut d.fences).push(FenceHighlights {
                        lines: j.lines,
                        spans,
                        offset: j.offset,
                    });
                }
            }
        }
        Arc::make_mut(&mut d.fences).sort_unstable_by_key(|f| f.lines.start);
    }
}

impl Document {
    pub fn progressive(
        rope: &Rope,
        visible: Range<usize>,
        stop: impl Fn() -> bool,
        mut emit: impl FnMut(Stage, Self),
    ) -> Self {
        #[cfg(feature = "md-native")]
        if window_limit(rope.len_bytes()) {
            return Self::default().markdown_windows(
                rope,
                &Pending::default(),
                &[visible],
                &stop,
                |d| emit(Stage::Visible, d),
            );
        }
        Self::parse_document(
            rope,
            stop,
            Progress {
                visible,
                emit: Some(&mut emit),
                sent: false,
                jobs: vec![],
                #[cfg(feature = "md-native")]
                references: None,
            },
        )
    }
}

#[test]
fn first_blocks_and_visible_fences_match_final_positions() {
    let t = Rope::from_str(&format!(
        "# H\n\n```rust\nfn amber(){{}}\n```\n\n{}```rust\nfn amber(){{}}\n```\n",
        "文本 **行**\n\n".repeat(160)
    ));
    let mut stages = vec![];
    let result = Document::progressive(&t, 0..8, || false, |phase, doc| stages.push((phase, doc)));
    assert_eq!(
        stages.iter().map(|p| p.0).collect::<Vec<_>>(),
        [Stage::Visible, Stage::Semantics, Stage::Highlight]
    );
    assert_eq!(result.fences.len(), 2);
    assert!(Arc::ptr_eq(
        &result.fences[0].spans,
        &result.fences[1].spans
    ));
    for n in 0..8 {
        let p = stages[0].1.line(&t, n, Mode::Reading, None, 0);
        let done = result.line(&t, n, Mode::Reading, None, 0);
        assert_eq!(p.text, done.text);
        assert_eq!(p.start, done.start);
    }
    let cold = Document::markdown(&t, || false);
    assert_eq!(cold.parse_stats().highlighted_bytes, 0);
    assert_eq!(result.fences, cold.fences);
}

#[test]
fn unconfirmed_tail_is_source_and_cannot_trigger_structure_actions() {
    let text = Rope::from_str("## 标题\n\n首屏\n\n- [ ] 任务\n\n# 下一节\n");
    let mut checked = false;
    let _ = Document::progressive(
        &text,
        0..2,
        || false,
        |stage, d| {
            if stage != Stage::Visible {
                return;
            }
            let at = text.line_to_byte(4);
            assert!(!d.trusted_line(4));
            assert_eq!(d.line(&text, 4, Mode::Reading, None, 0).text, "- [ ] 任务");
            assert!(!d.task_at(&text, at + 2));
            let mut b = violet_core::Buffer::new(text.clone());
            assert!(
                d.write_markdown(
                    &mut b,
                    &mut vec![violet_core::Selection::at(at + 2)],
                    writing::Action::Task
                )
                .unwrap()
                .is_none()
            );
            assert!(!b.dirty());
            checked = true;
        },
    );
    assert!(checked)
}
