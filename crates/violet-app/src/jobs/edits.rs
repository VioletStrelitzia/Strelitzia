//! Schedule derived views and apply the same edit bookkeeping to active and inactive tabs.
use super::*;
impl Violet {
    /// Only after explicit sequential navigation. Never open a dormant tab,
    /// touch the filesystem, or displace a cached document for a prediction.
    pub(crate) fn prepare_neighbor(&mut self, index: usize, cx: &mut Context<Self>) {
        let path = &self.tabs[index];
        let Some(next) = self.docs.get(path) else {
            return;
        };
        if !matches!(next.analysis, Analysis::Markdown)
            || next.parsed != 0
            || next.buffer.text().len_bytes() > 768 << 10
            || !matches!(next.parse, ParseState::Deferred)
            || next.unsaved()
            || image(path)
        {
            return;
        }
        let path = path.clone();
        let serial = self.view_serial;
        let generation = next.generation;
        let timer = cx.background_executor().timer(Duration::from_millis(60));
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |v, _| {
                if v.view_serial == serial
                    && v.jobs.low.get().is_none_or(queue::Queue::is_empty)
                    && let Some(next) = v.docs.get(&path)
                    && next.generation == generation
                    && next.parsed == 0
                    && !next.unsaved()
                    && matches!(next.parse, ParseState::Deferred)
                    && !v.panes.iter().any(|p| p.path == path)
                    && v.spare_cache() >= next.buffer.text().len_bytes().saturating_mul(6)
                {
                    v.schedule_parse(&path, true);
                }
            });
        })
        .detach();
    }

    pub(crate) fn start_parse(&mut self, path: &Path) {
        self.schedule_parse(path, false)
    }

    fn schedule_parse(&mut self, path: &Path, speculative: bool) {
        let Some(file) = self.docs.get_mut(path) else {
            return;
        };
        file.parse_due = None;
        file.parse = ParseState::Deferred;
        if !file.can_parse() || (!speculative && !self.panes.iter().any(|p| p.path == path)) {
            return;
        }
        let text = file.buffer.text().clone();
        let revision = file.buffer.revision();
        let generation = file.generation;
        let path = path.to_owned();
        let analysis = file.analysis.clone();
        let schema = file.schema.clone();
        let source_visible = schema.is_some()
            && self
                .panes
                .iter()
                .any(|p| p.path == path && p.mode == Mode::Source);
        let structured = matches!(analysis, Analysis::Data(_))
            && self
                .panes
                .iter()
                .any(|p| p.path == path && p.mode != Mode::Source);
        let previous = file.doc.clone();
        let epoch = file.parsed;
        let pending = file.pending.clone();
        let token = Cancel::default();
        file.parse = ParseState::Running(token.clone());
        let visible = self.panes.iter().find(|p| p.path == path).map(|p| {
            let r = p.view.visible_lines();
            r.start..r.end.max(r.start + 64)
        });
        let paint = if previous.paint_only(&text) {
            self.panes
                .iter()
                .filter(|p| p.path == path)
                .map(|p| p.view.visible_lines())
                .filter(|r| previous.unpainted(r.clone()))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let windows = file.windowed().then(|| {
            self.panes
                .iter()
                .filter(|p| p.path == path)
                .map(|p| {
                    let r = p.view.visible_lines();
                    r.start..r.end.max(r.start + 64)
                })
                .collect::<Box<[_]>>()
        });
        let foreground = {
            file.requested = windows.clone();
            !speculative && windows.is_none()
        };
        let foreground = foreground && paint.is_empty();
        let queued = Pane::probe_start();
        if !file.latest.submit(&self.jobs, foreground, move |events| {
            if token.stopped() {
                return;
            }
            let started = Instant::now();
            let mut projection_unchanged = false;
            let mut refresh = None;
            let parsed = match analysis {
                Analysis::Plain => return,
                Analysis::Mermaid => Document::mermaid(&text),
                Analysis::Data(template)
                    if schema.is_some()
                        && (structured
                            || previous
                                .snapshot()
                                .is_some_and(|s| s.source.is_instance(&text))) =>
                {
                    Document::for_trajectory(
                        template.format,
                        &text,
                        schema.as_ref().unwrap(),
                        Some((&previous, &pending)),
                        source_visible,
                        || token.stopped(),
                    )
                }
                Analysis::Data(template) => Document::for_template(
                    template,
                    &text,
                    Some((&previous, &pending)),
                    structured,
                    || token.stopped(),
                ),
                Analysis::Markdown if !paint.is_empty() => {
                    let Some(doc) = previous.highlight_visible(&text, &paint, || token.stopped())
                    else {
                        return;
                    };
                    super::markdown::trace(generation, doc.parse_stats());
                    doc
                }
                Analysis::Markdown if windows.is_some() => {
                    let doc = previous.markdown_windows(
                        &text,
                        &pending,
                        windows.as_deref().unwrap(),
                        &|| token.stopped(),
                        |part| {
                            if !token.stopped() {
                                super::markdown::trace_windows(generation, &part);
                                let _ = events.try_send(Event::Preview(super::markdown::Preview {
                                    path: path.clone(),
                                    token: token.clone(),
                                    generation,
                                    revision,
                                    stage: violet_document::Stage::Visible,
                                    doc: Arc::new(part),
                                }));
                            }
                        },
                    );
                    super::markdown::trace_windows(generation, &doc);
                    super::markdown::trace(generation, doc.parse_stats());
                    doc
                }
                Analysis::Markdown
                    if previous.blocks().is_none()
                        && visible.is_some()
                        && text.len_bytes() >= 64 << 10 =>
                {
                    let doc = Document::progressive(
                        &text,
                        visible.clone().unwrap(),
                        || token.stopped(),
                        |stage, part| {
                            if !token.stopped() {
                                let _ = events.try_send(Event::Preview(super::markdown::Preview {
                                    path: path.clone(),
                                    token: token.clone(),
                                    generation,
                                    revision,
                                    stage,
                                    doc: Arc::new(part),
                                }));
                            }
                        },
                    );
                    super::markdown::trace(generation, doc.parse_stats());
                    doc
                }
                Analysis::Markdown => {
                    let update = previous.update_markdown(&text, &pending, || token.stopped());
                    if let Some(queued) = queued {
                        tracing::info!(
                            owner = generation,
                            revision,
                            queue_us = started.saturating_duration_since(queued).as_micros(),
                            parse_us = started.elapsed().as_micros(),
                            cancelled = token.stopped(),
                            "Markdown timing"
                        );
                    }
                    super::markdown::trace(generation, update.delta.stats);
                    projection_unchanged = update.projection_unchanged;
                    refresh = super::markdown::refresh(epoch, &pending, &update);
                    update.document
                }
                Analysis::Code(language) => {
                    let updated =
                        Document::code(&language, &text, Some((&previous, &pending)), || {
                            token.stopped()
                        });
                    projection_unchanged = updated.matches_pending_code(&previous, &pending);
                    updated
                }
            };
            if !token.stopped() {
                let _ = events.send_blocking(Event::Parsed {
                    path,
                    token,
                    generation,
                    revision,
                    document: Arc::new(parsed),
                    projection_unchanged,
                    refresh,
                    rebuild_us: started.elapsed().as_micros() as u64,
                });
            }
        }) {
            file.parse = ParseState::Deferred;
            if !speculative {
                self.message = "Parsing queue busy".into();
            }
        }
    }
    // Each document owns at most one sleeping task. Typing moves its deadline.
    fn debounce_parse(&mut self, path: &Path, edited: Instant, cx: &mut Context<Self>) {
        let file = self.docs.get_mut(path).unwrap();
        let generation = file.generation;
        let delay = Duration::from_millis(if matches!(file.analysis, Analysis::Mermaid) {
            180
        } else if file.buffer.text().len_bytes() < 2 << 20 {
            12
        } else {
            100
        });
        let mut deadline = edited + delay;
        if file.parse_due.replace(deadline).is_some() {
            return;
        }
        let path = path.to_owned();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                // Input may already have caused a frame before this task is
                // polled. Charge that time to the quiet period exactly once.
                executor
                    .timer(deadline.saturating_duration_since(Instant::now()))
                    .await;
                let next = this.update(cx, |app, _| {
                    let file = app.docs.get(&path)?;
                    if file.generation != generation {
                        return None;
                    }
                    let latest = file.parse_due?;
                    if latest > Instant::now() {
                        return Some(latest);
                    }
                    // A composition only changes the displayed rope. The next
                    // render after cancellation or commit will resume parsing.
                    if app.composing_in(&path) {
                        app.docs.get_mut(&path)?.parse_due = None;
                        return None;
                    }
                    app.start_parse(&path);
                    None
                });
                let Ok(Some(latest)) = next else { break };
                deadline = latest;
            }
        })
        .detach();
    }
    pub fn after_edit(&mut self, changes: Vec<Change>, cx: &mut Context<Self>) {
        self.finish_edit(changes, false, cx);
    }

    pub(crate) fn finish_edit(
        &mut self,
        changes: Vec<Change>,
        typing: bool,
        cx: &mut Context<Self>,
    ) {
        if changes.is_empty() {
            return;
        }
        self.edited_path(self.pane().path.clone(), changes, typing, cx);
    }
    pub(crate) fn edited_path(
        &mut self,
        path: PathBuf,
        changes: Vec<Change>,
        typing: bool,
        cx: &mut Context<Self>,
    ) {
        if changes.is_empty() {
            return;
        }
        if self
            .navigation
            .gutter
            .as_ref()
            .is_some_and(|g| g.path == path)
        {
            self.navigation.gutter = None;
        }
        let active = self.panes.get(self.active).is_some_and(|p| p.path == path);
        if active {
            self.jobs.input_started();
        }
        let typing = typing && self.preview.as_ref() != Some(&path);
        if self.preview.as_ref() == Some(&path) {
            self.preview = None;
        }
        let f = self.docs.get_mut(&path).unwrap();
        let now = Instant::now();
        let generation = f.generation;
        if let Some(stop) = f.cool.take() {
            stop.stop();
        }
        let needs_parse = f.can_parse();
        f.cache_weight = 0;
        if needs_parse {
            f.parse = ParseState::Deferred;
            f.pending.record(f.buffer.text(), f.lines, &changes);
        } else if !matches!(f.analysis, Analysis::Plain)
            && (f.parse_due.is_some() || !matches!(f.parse, ParseState::Deferred) || f.parsed != 0)
        {
            f.parse = ParseState::Deferred;
            f.parsed = 0;
            f.parse_due = None;
            f.doc = Default::default();
            f.pending = Default::default();
        }
        f.lines = f.buffer.text().len_lines();
        for (i, p) in self.panes.iter_mut().enumerate() {
            if p.path == path {
                if i != self.active {
                    for s in &mut p.sel {
                        s.adjust(&changes)
                    }
                }
                p.highlight = None;
                p.view.folded.clear();
                p.view.anchor = violet_workbench::viewport_anchor(p.view.anchor, &changes);
                p.view.top = f.buffer.text().byte_to_line(p.view.anchor);
                p.view.follow = i == self.active;
            }
            for loc in p.back.iter_mut().chain(&mut p.forward) {
                if loc.path == path {
                    loc.adjust(&changes)
                }
            }
        }
        if let Some(loc) = self.places.get_mut(&path) {
            loc.adjust(&changes)
        }
        // Undoing back to the saved buffer invalidates an earlier draft
        // immediately. Do not wait another second, or start a writer for
        // a quick edit/undo which never reached disk in the first place.
        let clean = !f.unsaved() && f.save.is_none();
        let cleared = clean && (!f.drafted || self.jobs.write(Write::Journal(path.clone(), None)));
        let timer = !cleared && f.changed.is_none();
        if cleared {
            f.changed = None;
            f.drafted = false;
        } else {
            f.changed.get_or_insert(now);
        }
        f.last_input = Some(now);
        if needs_parse && active && self.data_mode() {
            // A field commit already represents a complete transaction. It
            // does not need the typing debounce, even for a multi-MiB table.
            self.start_parse(&path);
        } else if needs_parse && self.panes.iter().any(|p| p.path == path) {
            self.debounce_parse(&path, now, cx);
        }
        if timer {
            self.draft_timer(path, generation, cx);
        }
        self.message.clear();
        if active {
            self.debounce_tex(cx);
        }
        if typing && let Some(chrome) = &self.chrome {
            chrome.editor_changed(self.docks.outline, cx);
        } else {
            cx.notify();
        }
    }
    pub(crate) fn draft_timer(&self, path: PathBuf, generation: u64, cx: &mut Context<Self>) {
        let wait = cx.background_executor().timer(Duration::from_secs(1));
        cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |v, cx| {
                let Some(d) = v.docs.get_mut(&path) else {
                    return;
                };
                if d.generation != generation {
                    return;
                }
                let Some(start) = d.changed else { return };
                if matches!(v.dialog, Some(Dialog::Finishing(_)))
                    || d.save.is_some() && !ws::remote(&path)
                    || (start.elapsed() < Duration::from_secs(5)
                        && d.last_input.unwrap().elapsed() < Duration::from_millis(990))
                {
                    v.draft_timer(path, generation, cx);
                    return;
                }
                let draft = d.unsaved().then(|| (d.buffer.text().clone(), d.hash));
                if v.jobs.write(Write::Journal(path.clone(), draft)) {
                    d.drafted = d.unsaved();
                    d.changed = None
                } else {
                    v.draft_timer(path, generation, cx)
                }
            });
        })
        .detach();
    }
}
