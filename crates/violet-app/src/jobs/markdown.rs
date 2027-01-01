//! A cool result replaces only its exact source snapshot. A concurrent edit
//! cancels it immediately, even if the replacement parse is still debouncing.
use super::*;
// Only a single stable row can certify that every line outside the
// reparsed container has kept its identity and source mapping.
pub(super) fn refresh(
    epoch: u64,
    pending: &violet_document::Pending,
    update: &violet_document::MarkdownUpdate,
) -> Option<(u64, std::ops::Range<usize>)> {
    let delta = &update.delta;
    (!update.projection_unchanged
        && epoch != 0
        && delta.stats.fallback_reason == violet_document::Fallback::None
        && delta.previous == delta.changed
        && delta.changed.contains(&pending.single_line()?))
    .then(|| (epoch, delta.changed.clone()))
}

pub fn trace(owner: u64, s: violet_document::ParseStats) {
    static ACTIVE: OnceLock<bool> = OnceLock::new();
    if *ACTIVE.get_or_init(|| std::env::var_os("VIOLET_WORK_EVENTS").is_some()) {
        tracing::info!(owner,work_parsed_bytes=s.parsed_bytes,work_invalidated_blocks=s.invalidated_blocks,
            work_rebuilt_pages=s.rebuilt_pages,work_reused_pages=s.reused_pages,
            work_highlighted_bytes=s.highlighted_bytes,work_compacted_bytes=s.compacted_bytes,
            fallback_reason=?s.fallback_reason,work_cancelled_work=s.cancelled_work,"Markdown update");
    }
}

pub struct Cooled {
    path: PathBuf,
    generation: u64,
    revision: u64,
    from: std::sync::Weak<Document>,
    doc: Option<Arc<Document>>,
    token: Cancel,
}
impl Violet {
    pub(super) fn queue_cooling(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(d) = self.docs.get_mut(path) else {
            return;
        };
        if d.cool.is_some() {
            return;
        }
        let generation = d.generation;
        let revision = d.buffer.revision();
        let token = Cancel::default();
        d.cool = Some(token.clone());
        let path = path.to_path_buf();
        let wait = cx.background_executor().timer(Duration::from_millis(500));
        cx.spawn(async move |this, cx| {
            wait.await;
            if token.stopped() {
                return;
            }
            let _ = this.update(cx, |v, _| {
                let Some(d) = v.docs.get_mut(&path) else {
                    return;
                };
                if d.generation != generation || d.buffer.revision() != revision {
                    return;
                }
                let doc = d.doc.clone();
                let from = Arc::downgrade(&doc);
                let visible = v
                    .panes
                    .iter()
                    .filter(|p| p.path == path)
                    .map(|p| p.view.visible_lines())
                    .reduce(|a, b| a.start.min(b.start)..a.end.max(b.end))
                    .unwrap_or(0..0);
                let target = path.clone();
                if !v.jobs.submit(false, move |events| {
                    if token.stopped() {
                        return;
                    }
                    let next = doc.cold_slice(visible, || token.stopped()).map(Arc::new);
                    if !token.stopped() {
                        let _ = events.send_blocking(Event::Cooled(Cooled {
                            path: target,
                            generation,
                            revision,
                            from,
                            doc: next,
                            token,
                        }));
                    }
                }) {
                    d.cool = None
                }
            });
        })
        .detach();
    }
    pub(super) fn finish_cooling(&mut self, c: Cooled, cx: &mut Context<Self>) {
        if c.token.stopped() {
            return;
        }
        let Some(d) = self.docs.get_mut(&c.path) else {
            return;
        };
        if d.generation != c.generation || d.buffer.revision() != c.revision {
            return;
        }
        d.cool = None;
        if let Some(new) = c.doc
            && c.from.ptr_eq(&Arc::downgrade(&d.doc))
        {
            trace(d.generation, new.parse_stats());
            d.doc = new;
            if d.cache_weight != 0 {
                d.cache_weight = d.doc.reclaimable(d.buffer.text().len_bytes())
            }
            if d.doc.hot_pages() > 0 {
                self.queue_cooling(&c.path, cx);
            }
        }
    }
}

pub struct Preview {
    pub(super) path: PathBuf,
    pub(super) token: Cancel,
    pub(super) generation: u64,
    pub(super) revision: u64,
    pub(super) doc: Arc<Document>,
    pub(super) stage: violet_document::Stage,
}
impl Violet {
    pub(super) fn install_preview(&mut self, p: Preview, cx: &mut Context<Self>) {
        if p.token.stopped()
            || self.composing_in(&p.path)
            || !self.panes.iter().any(|pane| pane.path == p.path)
        {
            return;
        }
        if let Some(d) = self.docs.get_mut(&p.path)
            && d.generation == p.generation
            && d.buffer.revision() == p.revision
            && matches!(d.parse, ParseState::Running(_))
        {
            d.doc = p.doc;
            // This snapshot already has coordinates in the current revision.
            d.pending = Default::default();
            d.parsed += 1;
            tracing::info!(owner=p.generation,stage=?p.stage,"Markdown foreground ready");
            cx.notify();
        }
    }
}

pub(super) fn trace_windows(owner: u64, d: &Document) {
    if tracing::enabled!(tracing::Level::INFO)
        && std::env::var_os("VIOLET_WORK_EVENTS").is_some()
        && let Some(s) = d.window_stats()
    {
        tracing::info!(
            owner,
            indexed = s.indexed,
            checkpoints = s.checkpoints,
            projected = s.projected,
            work_window_scan = s.scanned_bytes,
            work_reference_scan = s.reference_bytes,
            raw_regions = s.source_regions,
            complete = s.complete,
            reused = s.reused,
            truncated = s.truncated,
            "Markdown window"
        );
    }
}
impl Violet {
    /// Cached chrome can repaint one pane without rendering the root view.
    /// Inspect demand after paint so jumps and wheel scrolling use actual line bounds.
    pub(crate) fn demand_markdown(&mut self, i: usize) {
        let pane = &self.panes[i];
        let path = &pane.path;
        let file = &self.docs[path];
        let r = pane.view.visible_lines();
        if matches!(file.parse, ParseState::Ready)
            && file.doc.unpainted(r.clone())
            && file.parse_due.is_none()
            && !self.composing_in(path)
        {
            self.start_parse(&path.clone());
            return;
        }
        {
            if !file.windowed() || file.parse_due.is_some() || self.composing_in(path) {
                return;
            }
            if file.doc.window_covers(r.clone()) && !matches!(file.parse, ParseState::Deferred) {
                return;
            }
            if matches!(file.parse, ParseState::Running(_))
                && file.requested.as_ref().is_some_and(|views| {
                    views.iter().any(|v| {
                        v.start.saturating_sub(48) <= r.start && r.start < v.end.saturating_add(48)
                    })
                })
            {
                return;
            }
            self.start_parse(&path.clone());
        }
    }
}
