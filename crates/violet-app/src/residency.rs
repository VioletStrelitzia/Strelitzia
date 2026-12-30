//! The text and undo history belong to the tab. Only derived views are disposable.
use super::*;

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
        let used = self.docs.values().map(|d| d.cache_weight).sum::<usize>();
        self.projection_budget()
            .saturating_sub(used + self.cache.decoded_bytes())
    }

    pub(super) fn trim_inactive(&mut self) {
        let budget = self.projection_budget();
        let mut used = self.cache.decoded_bytes();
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
                doc.cache_weight = doc.doc.cache_weight(doc.buffer.text().len_bytes()).max(1);
            }
            used += doc.cache_weight;
        }
        if used <= budget {
            return;
        }
        let mut cold: Vec<_> = self
            .docs
            .iter_mut()
            .filter(|(path, d)| {
                d.cache_weight != 0 && !self.panes.iter().any(|pane| pane.path == **path)
            })
            .map(|(_, d)| d)
            .collect();
        cold.sort_unstable_by_key(|d| d.last_shown);
        for doc in cold {
            if used <= budget {
                break;
            }
            used -= std::mem::take(&mut doc.cache_weight);
            tracing::info!(used, budget, dirty = doc.unsaved(), "projection evicted");
            doc.parsed = 0;
            doc.parse = ParseState::Deferred;
            doc.pending = Default::default();
            let old = std::mem::take(&mut doc.doc);
            // Large trees have many allocations. Use the existing bounded low-priority queue.
            self.jobs.submit(false, move |_| drop(old));
        }
    }
}
