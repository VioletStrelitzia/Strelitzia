//! The text and undo history belong to the tab. Only derived views are disposable.
use super::*;
use violet_workbench::{
    DocumentId,
    residency::{Resource, ResourceBudget},
};

/// Keep large parser scratch buffers out of long-lived worker heaps. glibc's
/// adaptive threshold otherwise grows as successive document parses finish.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
pub(super) fn prepare_allocator(parallel_input: bool) {
    if std::env::vars_os().any(|(key, _)| {
        let key = key.as_encoded_bytes();
        key.starts_with(b"MALLOC_") || matches!(key, b"GLIBC_TUNABLES" | b"LD_PRELOAD")
    }) {
        return;
    }
    // SAFETY: integer-only glibc option, set once before starting GPUI workers.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
        // Four decoders, font discovery and the driver allocate concurrently
        // on a large launch. Do not reserve their headroom on empty launches.
        libc::mallopt(libc::M_ARENA_MAX, if parallel_input { 12 } else { 4 });
        libc::mallopt(libc::M_TOP_PAD, 8192);
    }
}

pub(super) enum ParseState {
    Deferred,
    Running(Cancel),
    Ready,
}

impl Drop for ParseState {
    fn drop(&mut self) {
        if let Self::Running(token) = self {
            token.stop();
        }
    }
}

impl Violet {
    /// Start after draining the load queue, so a batch of opens parses only visible tabs.
    pub(super) fn parse_visible(&mut self) {
        for i in 0..self.panes.len() {
            let path = &self.panes[i].path;
            let doc = &self.docs[path];
            // A reload, draft or source edit can take a structured file
            // outside the analysis limit. Never leave a stale editable grid.
            if matches!(doc.analysis, Analysis::Data(_))
                && !doc.can_parse()
                && self.panes[i].mode != Mode::Source
            {
                let pane = &mut self.panes[i];
                pane.mode = Mode::Source;
                pane.view.invalidate();
                pane.view
                    .jump(doc.buffer.text().byte_to_line(pane.cursor()));
                continue;
            }
            let missing_data = self.panes[i].mode != Mode::Source
                && doc.template().is_some()
                && matches!(doc.parse, ParseState::Ready)
                && doc.doc.data.is_none();
            let missing_source = self.panes[i].mode == Mode::Source
                && doc.schema.is_some()
                && matches!(doc.parse, ParseState::Ready)
                && doc.doc.needs_trace_source();
            if (matches!(doc.parse, ParseState::Deferred) || missing_data || missing_source)
                && doc.parse_due.is_none()
                && !self.composing_in(path)
                && doc.can_parse()
            {
                self.start_parse(&path.clone());
            }
        }
    }

    fn projection_budget(&self) -> usize {
        self.config.cache_mib.unwrap_or(32).clamp(32, 512) << 20
    }

    pub(super) fn spare_cache(&self) -> usize {
        let used = self.docs.values().map(|d| d.cache_weight).sum::<usize>()
            + self.review.semantics.bytes();
        ResourceBudget {
            limit: self.projection_budget(),
            used: used + self.cache.decoded_bytes(),
        }
        .remaining()
    }

    pub(super) fn trim_inactive(&mut self) {
        let budget = self.projection_budget();
        let mut used = self.cache.decoded_bytes() + self.review.semantics.bytes();
        for (path, doc) in &mut self.docs {
            if self.panes.iter().any(|p| p.path == *path) {
                continue;
            }
            // Retain the edit map with its old projection until the new parse arrives.
            if !matches!(doc.parse, ParseState::Ready) {
                doc.parse_due = None;
                doc.parse = ParseState::Deferred;
            }
            if doc.parsed != 0 && doc.cache_weight == 0 {
                // Revisiting a tab changes its age, not the size of its projection.
                doc.cache_weight = doc.doc.reclaimable(doc.buffer.text().len_bytes()).max(1);
            }
            used += doc.cache_weight;
        }
        if used <= budget {
            return;
        }
        // A read-only book has no undo history. Its text, projection and the
        // archive descriptor form a single mount. Drop them together under
        // pressure, keeping the tab and reading position for lazy reopen.
        if self
            .docs
            .values()
            .any(|d| d.reading.is_some() || d.workbook.is_some())
        {
            let mut books: Vec<_> = self
                .docs
                .iter()
                .filter(|(path, d)| {
                    (d.reading.as_ref().is_some_and(|r| !r.saving) || d.workbook.is_some())
                        && !self.panes.iter().any(|p| p.path == **path)
                        && !d.unsaved()
                })
                .map(|(path, d)| (d.last_shown, path.clone(), d.cache_weight))
                .collect();
            books.sort_unstable_by_key(|b| b.0);
            for (_, path, size) in books {
                if used <= budget {
                    return;
                }
                self.save_reading_position(&path);
                let old = self.docs.remove(&path);
                self.jobs.submit(false, move |_| drop(old));
                used = used.saturating_sub(size);
            }
        }
        let ledger = ResourceBudget {
            limit: budget,
            used,
        };
        let mut cold: Vec<_> = self
            .docs
            .iter()
            .filter(|(_, d)| d.reading.is_none() && d.workbook.is_none() && d.cache_weight > 0)
            .map(|(path, doc)| Resource {
                owner: DocumentId(doc.generation),
                bytes: doc.cache_weight,
                rebuild_us: doc.rebuild_us,
                last_used: doc.last_shown,
                visits: doc.visits,
                visible: self.panes.iter().any(|p| p.path == *path),
                disposable: true,
            })
            .collect();
        // FileDoc never moves out of the map for editable text. Only the derived
        // projection is an eviction candidate, even for an unsaved document.
        let victims: HashSet<_> = ledger.victims(&mut cold).collect();
        for (path, doc) in &mut self.docs {
            if !victims.contains(&DocumentId(doc.generation))
                || doc.reading.is_some()
                || doc.workbook.is_some()
                || self.panes.iter().any(|p| p.path == *path)
            {
                continue;
            }
            used -= std::mem::take(&mut doc.cache_weight);
            tracing::info!(
                used,
                budget,
                dirty = doc.unsaved(),
                rebuild_us = doc.rebuild_us,
                visits = doc.visits,
                "projection evicted"
            );
            doc.parsed = 0;
            doc.parse = ParseState::Deferred;
            doc.pending = Default::default();
            let old = std::mem::take(&mut doc.doc);
            // Large trees have many allocations. Use the existing bounded low-priority queue.
            self.jobs.submit(false, move |_| drop(old));
        }
    }
}

#[derive(Default)]
pub(crate) struct MemoryEstimate {
    pub text: usize,
    pub history: usize,
    pub derived: usize,
    pub layout: usize,
    pub images: usize,
    pub tiles: usize,
    pub path_index: usize,
    pub page_text: usize,
    pub texture_bytes: usize,
}

impl Violet {
    pub(crate) fn memory_for(&self, path: &Path, doc: &FileDoc) -> MemoryEstimate {
        let text = doc.buffer.text().len_bytes();
        let layout = self
            .panes
            .iter()
            .filter(|p| p.path == path)
            .map(|p| {
                p.view.layout_bytes()
                    + p.reader
                        .as_ref()
                        .map_or(0, |r| r.body.view.layout_bytes() + r.text.len_bytes())
            })
            .sum();
        MemoryEstimate {
            text,
            history: doc.buffer.history_bytes(),
            layout,
            derived: if doc.workbook.is_some() {
                doc.cache_weight.saturating_sub(text)
            } else {
                doc.doc.cache_weight(text).saturating_sub(text)
            } + doc.reading.as_ref().map_or(0, |r| r.extra_bytes())
                + self
                    .navigation
                    .gutter
                    .as_ref()
                    .filter(|g| g.path == path)
                    .map_or(0, |g| g.colors.len())
                + doc.comparison.as_ref().map_or(0, |view| {
                    view.lines.capacity() * size_of::<ws::PatchLine>() + view.colors.len()
                }),
            images: self.cache.image_bytes(path),
            tiles: self.tex.for_file(path),
            ..Default::default()
        }
    }
    pub(crate) fn memory_totals(&self) -> MemoryEstimate {
        let mut m = MemoryEstimate {
            images: self.cache.decoded_bytes(),
            tiles: self.tex.raster_bytes() + self.diagram_tiles.raster_bytes(),
            page_text: self.tex.text_bytes(),
            path_index: self.review.paths.allocated() + self.review.semantics.bytes(),
            texture_bytes: self.cache.decoded_bytes()
                + self.diagram_tiles.raster_bytes()
                + self.tex.upload_bytes(),
            ..Default::default()
        };
        for (path, d) in &self.docs {
            let w = self.memory_for(path, d);
            m.text += w.text;
            m.history += w.history;
            m.derived += w.derived;
            m.layout += w.layout;
        }
        m
    }
    pub(crate) fn show_memory(&mut self) {
        let n = self.memory_totals();
        tracing::info!(
            tabs = self.tabs.len(),
            loaded = self.docs.len(),
            text = n.text,
            history = n.history,
            derived = n.derived,
            layout = n.layout,
            images = n.images,
            tiles = n.tiles,
            "memory ledger"
        );
        self.docks.show(Side::Memory);
    }
}

impl Violet {
    pub(crate) fn release_closed(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.cache.decoded_bytes() > 0 {
            self.cache.release_unused(w)
        }
        if !std::mem::take(&mut self.reclaim_after_close) {
            return;
        }
        // Leave user tuning alone. Reclaim free arenas after the final close
        // of a large batch, never during an edit, redraw or program launch.
        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        if std::env::var_os("VIOLET_IDLE_TRIM").as_deref() != Some(std::ffi::OsStr::new("0"))
            && !std::env::vars_os().any(|(k, _)| {
                k.as_encoded_bytes().starts_with(b"MALLOC_")
                    || k == "GLIBC_TUNABLES"
                    || k == "LD_PRELOAD"
            })
        {
            let wait = cx.background_executor().timer(Duration::from_millis(350));
            cx.spawn(async move |this, cx| {
                wait.await;
                let _ = this.update(cx, |v, _| {
                    if v.docs.is_empty() && v.bulk.is_empty() {
                        v.jobs.submit(false, move |_| {
                            // SAFETY: glibc owns all memory it considers. No
                            // allocated object or shared mapping is invalidated.
                            let trimmed = unsafe { libc::malloc_trim(0) };
                            tracing::info!(trimmed, "released idle arenas");
                        });
                    }
                });
            })
            .detach();
        }
        #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
        let _ = cx;
    }
}
