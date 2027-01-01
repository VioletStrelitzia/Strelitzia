//! Native trial, local Markdown only. Keep the editor's original Rope,
//! undo and file identity. A projection is an evictable view, never a save buffer.
use super::*;
use violet_markdown::{BlockIndex, Builder, LARGE_THRESHOLD, WINDOW_BUDGET};
use violet_markdown_native::atlas::{Atlas, Window, Work};

pub fn window_limit(bytes: usize) -> bool {
    bytes > LARGE_THRESHOLD
}

#[derive(Clone, Debug, Default)]
pub struct WindowStats {
    pub indexed: usize,
    pub checkpoints: usize,
    pub projected: usize,
    pub source_regions: usize,
    pub scanned_bytes: usize,
    pub reference_bytes: usize,
    pub reused: usize,
    pub complete: bool,
    pub truncated: bool,
}
pub(super) struct Windows {
    index: Arc<Atlas>,
    regions: Vec<Window>,
    work: Work,
}
impl Windows {
    pub fn extra_bytes(&self) -> usize {
        // The ordinary Document already charges the shared outline.
        self.index.without_titles() + self.regions.capacity() * size_of::<Window>()
    }
    fn covers(&self, range: Range<usize>) -> bool {
        let mut n = range.start;
        for w in &self.regions {
            if w.lines.start > n {
                break;
            }
            n = n.max(w.lines.end);
            if n >= range.end {
                return true;
            }
        }
        range.is_empty()
    }
}

fn extend(index: &Atlas, requests: &[Range<usize>], total: usize) -> Vec<Window> {
    let mut regions = vec![];
    for req in requests.iter().take(2) {
        let start = req.start.min(total - 1);
        let height = req.len().clamp(16, 256);
        let r = start.saturating_sub(height)..(start + height * 2).min(total);
        regions.extend(index.select(r));
    }
    regions.sort_unstable_by_key(|v| v.lines.start);
    regions.dedup_by_key(|v| v.lines.start);
    regions
}

#[derive(Default)]
struct Assembly {
    last: usize,
    blocks: BlockIndex,
    bytes: usize,
    doc: Document,
    stats: ParseStats,
}
impl Assembly {
    fn skip(&mut self, text: &Rope, to: usize) {
        if to <= self.last {
            return;
        }
        let length = text.line_to_byte(to) - text.line_to_byte(self.last);
        self.append(Builder::default().finish(length, to - self.last));
        self.last = to;
    }
    fn append(&mut self, blocks: BlockIndex) {
        let end = self.blocks.len();
        self.blocks = self.blocks.splice(end..end, blocks);
    }

    fn push(&mut self, text: &Rope, w: &Window, index: &Atlas, stop: &impl Fn() -> bool) -> bool {
        let range = w.lines.clone();
        let first = range.start;
        let base = text.line_to_byte(first);
        let end = text.line_to_byte(range.end);
        // RopeSlice into Rope shares interior nodes and detached edge leaves.
        // Every local byte range below originates in this same snapshot.
        let piece = Rope::from(text.byte_slice(base..end));
        let mut part = Document::parse_document(
            &piece,
            stop,
            progressive::Progress {
                visible: 0..piece.len_lines(),
                emit: None,
                sent: false,
                jobs: vec![],
                references: Some(index.references()),
            },
        );
        if stop() {
            return false;
        }
        self.stats.parsed_bytes += piece.len_bytes();
        let weight = part.reclaimable(piece.len_bytes());
        if self.bytes + weight > WINDOW_BUDGET / 2 {
            return false;
        }
        let Some(local) = part.md.take() else {
            return false;
        };
        let mut blocks = local.blocks;
        if piece.len_lines() > range.len() {
            let last = blocks.len() - 1;
            blocks = blocks.resized_lines(last, 0, -1);
        }
        let Some(rows) = self.doc.rows.splice(
            range.clone(),
            text.len_lines(),
            range.len(),
            std::mem::take(&mut part.rows),
            base,
            0,
        ) else {
            return false;
        };
        self.skip(text, first);
        self.doc.rows = rows;
        self.stats.invalidated_blocks += blocks.len();
        self.stats.rebuilt_pages += local.stats.rebuilt_pages;
        self.stats.highlighted_bytes += local.stats.highlighted_bytes;
        self.append(blocks);
        self.last = range.end;
        self.bytes += weight;
        Arc::make_mut(&mut self.doc.fences).extend(part.fences.iter().map(|f| FenceHighlights {
            lines: first + f.lines.start..first + f.lines.end,
            offset: f.offset,
            spans: f.spans.clone(),
        }));
        Arc::make_mut(&mut self.doc.diagrams).extend(
            part.diagrams
                .iter()
                .map(|(k, (z, item))| (first + k, (first + z, item.clone()))),
        );
        Arc::make_mut(&mut self.doc.folds).extend(
            part.folds
                .iter()
                .map(|(a, z)| (first + a, (first + z).min(range.end - 1))),
        );
        true
    }
}
impl Document {
    fn windows(&self) -> Option<&Windows> {
        self.md.as_ref()?.windows.as_deref()
    }
    pub(super) fn projected_region(&self, n: usize) -> bool {
        self.windows().is_some_and(|v| {
            v.regions
                .iter()
                .any(|r| !r.source_only && r.lines.contains(&n))
        })
    }
    pub fn window_covers(&self, visible: Range<usize>) -> bool {
        let Some(md) = self.md.as_ref() else {
            return false;
        };
        md.windows
            .as_ref()
            .is_some_and(|w| w.covers(visible.start..visible.end.min(md.text.len_lines())))
    }
    pub fn window_stats(&self) -> Option<WindowStats> {
        let w = self.windows()?;
        Some(WindowStats {
            indexed: w.index.through(),
            checkpoints: w.index.checkpoints(),
            projected: w.regions.iter().filter(|r| !r.source_only).count(),
            source_regions: w.regions.iter().filter(|r| r.source_only).count(),
            complete: w.index.is_complete(),
            truncated: w.index.incomplete_index(),
            scanned_bytes: w.work.scanned_bytes,
            reference_bytes: w.work.reference_bytes,
            reused: w.work.reused,
        })
    }
    fn materialize(
        text: &Rope,
        views: &[Range<usize>],
        index: Arc<Atlas>,
        work: Work,
        stop: &impl Fn() -> bool,
    ) -> Self {
        let mut regions = extend(&index, views, text.len_lines());
        let mut stage = Assembly::default();
        for r in &mut regions {
            if stop() {
                return Self::default();
            }
            if r.source_only || !stage.push(text, r, &index, stop) {
                r.source_only = true;
                stage.stats.fallback_reason = Fallback::WindowLimit
            }
        }
        if stop() {
            return Self::default();
        }
        stage.skip(text, text.len_lines());
        stage.doc.outline = index.titles();
        let mut state = markdown::State::new(text);
        state.blocks = stage.blocks;
        state.stats = stage.stats;
        state.windows = Some(Arc::new(Windows {
            index,
            regions,
            work,
        }));
        stage.doc.md = Some(Box::new(state));
        stage.doc
    }

    /// The first delivery may lack global references. The final delivery
    /// uses the same byte anchors and the complete, bounded reference map.
    pub fn markdown_windows(
        &self,
        text: &Rope,
        pending: &Pending,
        views: &[Range<usize>],
        stop: &impl Fn() -> bool,
        mut preview: impl FnMut(Self),
    ) -> Self {
        if !window_limit(text.len_bytes()) {
            return Self::full_markdown(text, stop);
        }
        if stop() {
            return Self::default();
        }
        let mut index = None;
        if let Some(meta) = &self.md
            && let Some(old) = self.windows()
            && old.index.is_complete()
        {
            if meta.text.is_instance(text) {
                let work = Work {
                    reused: old.index.checkpoints(),
                    ..Default::default()
                };
                return Self::materialize(text, views, old.index.clone(), work, stop);
            }
            if let Some((prefix, suffix)) = pending.unchanged {
                if views.iter().all(|r| self.window_covers(r.clone()))
                    && let Some(n) = pending.single_line()
                    && self.trusted_line(n)
                    && let Some(mut changed) = self.reparse_line(text, pending, stop)
                {
                    if let Some(v) = changed.document.md.as_mut() {
                        v.windows = Some(Arc::new(Windows {
                            index: old.index.clone(),
                            regions: old.regions.clone(),
                            work: Work {
                                reused: old.index.checkpoints(),
                                ..Default::default()
                            },
                        }));
                    }
                    return changed.document;
                }
                index = old.index.revise(&meta.text, text, prefix, suffix, stop)
            }
        }
        if index.is_none() && !stop() {
            let end = views
                .iter()
                .map(|v| v.end)
                .min()
                .unwrap_or(64)
                .min(text.len_lines());
            let send = |partial: &Atlas| {
                if !stop() {
                    let doc = Self::materialize(
                        text,
                        views,
                        Arc::new(partial.clone()),
                        partial.work,
                        stop,
                    );
                    if !stop() {
                        preview(doc)
                    }
                }
            };
            index = if let Some(meta) = &self.md
                && meta.text.is_instance(text)
                && let Some(old) = self.windows()
                && !old.index.is_complete()
            {
                old.index.continued(text, end, stop, send)
            } else {
                Atlas::build(text, end, stop, send)
            }
        }
        let Some(complete) = index else {
            return Self::default();
        };
        let work = complete.work;
        Self::materialize(text, views, Arc::new(complete), work, stop)
    }
}

#[cfg(test)]
mod tests;
