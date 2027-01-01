use super::*;
#[derive(Clone)]
pub(super) struct Deferred {
    lines: Range<usize>,
    language: Arc<str>,
    offset: usize,
}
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
        if self.emit.is_some() && t.len_bytes() >= 64 << 10 && !prefetch.is_empty() {
            // Byte offsets go stale on an earlier edit. Keep line identities
            // plus an offset relative to the opening fence instead.
            d.deferred = Some(Arc::new(
                prefetch
                    .drain(..)
                    .map(|j| Deferred {
                        language: j.language.into(),
                        lines: j.lines,
                        offset: j.offset,
                    })
                    .collect(),
            ));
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
            &stop,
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

impl Document {
    pub(super) fn deferred_weight(&self) -> usize {
        self.deferred.as_ref().map_or(0, |jobs| {
            jobs.capacity() * size_of::<Deferred>()
                + jobs.iter().map(|j| j.language.len()).sum::<usize>()
        })
    }
    pub(super) fn shift_unpainted(&mut self, cut: &Range<usize>, shift: isize) {
        let Some(jobs) = self.deferred.as_mut() else {
            return;
        };
        let i = jobs.partition_point(|j| j.lines.start < cut.start);
        if i == jobs.len() || shift == 0 && jobs[i].lines.start >= cut.end {
            return;
        }
        let list = Arc::make_mut(jobs);
        list.retain_mut(|job| {
            if job.lines.start < cut.start {
                return true;
            }
            if job.lines.start < cut.end {
                return false;
            }
            job.lines = shifted(&job.lines, shift);
            true
        });
        if list.is_empty() {
            self.deferred = None
        }
    }
    pub fn unpainted(&self, visible: Range<usize>) -> bool {
        let Some(jobs) = &self.deferred else {
            return false;
        };
        let i = jobs.partition_point(|j| j.lines.end <= visible.start);
        jobs.get(i).is_some_and(|j| j.lines.start < visible.end)
    }
    pub fn paint_only(&self, text: &Rope) -> bool {
        self.deferred.is_some() && self.md.as_ref().is_some_and(|s| s.text.is_instance(text))
    }
    pub fn highlight_visible(
        &self,
        text: &Rope,
        views: &[Range<usize>],
        stop: impl Fn() -> bool,
    ) -> Option<Self> {
        if stop() || !self.paint_only(text) {
            return None;
        }
        let jobs = self.deferred.as_ref()?;
        let mut ready = Vec::new();
        let mut left = Vec::new();
        for j in jobs.iter() {
            if stop() {
                return None;
            }
            if views
                .iter()
                .any(|r| j.lines.start < r.end && r.start < j.lines.end)
            {
                ready.push(FenceJob {
                    lines: j.lines.clone(),
                    language: j.language.as_ref().into(),
                    offset: j.offset,
                    content: text.line_to_byte(j.lines.start)..text.line_to_byte(j.lines.end),
                })
            } else {
                left.push(j.clone())
            }
        }
        if ready.is_empty() {
            return None;
        }
        let mut d = self.share_markdown();
        d.deferred = (!left.is_empty()).then(|| Arc::new(left));
        let mut stats = ParseStats {
            invalidated_blocks: ready.len(),
            reused_pages: self.rows.page_count(),
            ..Default::default()
        };
        let mut stage = Progress {
            jobs: ready,
            visible: 0..text.len_lines(),
            emit: None,
            sent: false,
            #[cfg(feature = "md-native")]
            references: None,
        };
        stage.highlight(&mut d, text, &stop, &mut stats);
        if stop() {
            return None;
        }
        d.md.as_mut()?.stats = stats;
        Some(d)
    }
}

#[test]
fn offscreen_queries_wait_and_follow_newlines() {
    let body = "```rust\nfn second(){ let n = 2; }\n```\n";
    let src = format!(
        "```rust\nfn first(){{}}\n```\n\n段落 **一**\n\n{}{body}",
        "一段中文\n\n".repeat(5100)
    );
    let t = Rope::from_str(&src);
    assert!(t.len_bytes() > 64 << 10);
    let d = Document::progressive(&t, 0..7, || false, |_, _| {});
    assert_eq!(d.fences.len(), 1);
    let initial = d.fences[0].spans.clone();
    let at = src.find("段落").unwrap() + 3;
    let mut changed = t.clone();
    changed.insert(changed.byte_to_char(at), "\n");
    let mut p = Pending::default();
    p.record(
        &changed,
        t.len_lines(),
        &[Change {
            range: at..at,
            inserted: 1,
        }],
    );
    let delta = d.update_markdown(&changed, &p, || false);
    let n = changed.len_lines() - 3;
    let doc = delta.document;
    assert!(doc.unpainted(n..n + 1));
    assert!(!doc.unpainted(0..4));
    assert!(doc.highlight_visible(&t, &[n..n + 1], || false).is_none());
    assert!(
        doc.highlight_visible(&changed, &[n..n + 1], || true)
            .is_none()
    );
    let next = doc
        .highlight_visible(&changed, &[n..n + 1], || false)
        .unwrap();
    assert!(!next.unpainted(n..n + 1));
    assert!(Arc::ptr_eq(&initial, &next.fences[0].spans));
    let full = Document::markdown(&changed, || false);
    assert_eq!(next.fences, full.fences);
    for mode in [Mode::Reading, Mode::Live, Mode::Source] {
        assert_eq!(
            next.line(&changed, n, mode, None, 0),
            full.line(&changed, n, mode, None, 0)
        );
    }
}
