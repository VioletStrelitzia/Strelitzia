//! Tab and split-pane lifecycle. Navigation only moves between resolved paths.
use super::*;
/// An explicit source line is the only navigation intent that requests
/// source mode. A search result keeps its byte range through async loading.
pub(super) type OpenAt = violet_workbench::NavigationTarget<ws::review::Location, Place>;
impl Violet {
    /// Session placeholders belonging to paused roots remain visible. A tab
    /// which is already loaded (possibly with a draft) is always accessible.
    pub(super) fn locked_tab(&self, path: &Path) -> bool {
        self.navigation.paused.blocks(path) && !self.docs.contains_key(path)
    }

    pub(super) fn adjacent_tab(&self, index: usize, forward: bool) -> Option<usize> {
        violet_workbench::adjacent(&self.tabs, index, forward, |path| !self.locked_tab(path))
    }

    pub(super) fn switch(&mut self, p: PathBuf, line: Option<usize>, split: bool, record: bool) {
        if !self.docs.contains_key(&p) {
            if self.tabs.contains(&p) {
                self.open_resolved(p, line, split, false);
            }
            return;
        }
        self.show_loaded(p, line.into(), split, record);
    }
    pub(super) fn show_loaded(&mut self, p: PathBuf, at: OpenAt, split: bool, record: bool) {
        let (line, destination, hit) = match at {
            OpenAt::Reading { passage, .. } => {
                if !self.docs.get(&p).is_some_and(|d| d.reading.is_some()) {
                    self.message = "Unsupported book".into();
                    return;
                }
                self.docs
                    .get_mut(&p)
                    .unwrap()
                    .reading
                    .as_mut()
                    .unwrap()
                    .jump = Some(passage);
                if let Some(i) = self.panes.iter().position(|pane| pane.path == p) {
                    self.active = i;
                    self.view_serial += 1;
                    return;
                }
                (None, None, None)
            }
            OpenAt::Default => (None, None, None),
            OpenAt::Line(n) => (Some(n), None, None),
            OpenAt::Restore(place) => (None, Some(*place), None),
            OpenAt::Search { hit, .. } => {
                // In a split prefer the requested pane. If only the peer
                // already has this document open, reuse it on a normal jump.
                let target = if split { 1 - self.active } else { self.active };
                let visible = self
                    .panes
                    .get(target)
                    .filter(|pane| pane.path == p)
                    .map(|_| target)
                    .or_else(|| {
                        (!split)
                            .then(|| self.panes.iter().position(|pane| pane.path == p))
                            .flatten()
                    });
                if let Some(i) = visible {
                    self.active = i;
                    self.follow_review_hit(*hit, true);
                    return;
                }
                (None, None, Some(hit))
            }
        };
        self.enlarged = None;
        self.ime = None;
        self.message.clear();
        if !untitled(&p)
            && !log_view::is_log(&p)
            && !compare::virtual_file(&p)
            && self.recent.first() != Some(&p)
        {
            self.recent.retain(|path| *path != p);
            self.recent.truncate(63);
            self.recent.insert(0, p.clone());
        }
        if !self.tabs.contains(&p) {
            self.tabs.push(p.clone())
        }
        let before = self.panes.get(self.active).map(Pane::place);
        if let Some(b) = before.as_ref() {
            self.places.insert(b.path.clone(), b.clone());
        }
        let f = &self.docs[&p];
        let t = f.buffer.text();
        let mut place = destination
            .or_else(|| self.places.get(&p).cloned())
            .unwrap_or_else(|| {
                let rich = f.template().map_or_else(
                    || f.rich(&p),
                    |template| template.open_as_data && t.len_bytes() > 0,
                );
                initial_place(p.clone(), rich, self.width, &self.config)
            });
        if f.workbook.is_some() {
            place.mode = Mode::Live;
        } else if matches!(f.analysis, Analysis::Mermaid) {
            if line.is_some()
                || !f.can_parse()
                || t.len_bytes() > violet_document::DIAGRAM_LIMIT
                || t.len_lines() > 193
                || t.len_bytes() == 0
            {
                place.mode = Mode::Source;
            } else if split && hit.is_none() && before.as_ref().is_some_and(|b| b.path == p) {
                place.mode = if place.mode == Mode::Source {
                    Mode::Reading
                } else {
                    Mode::Source
                };
            } else if place.mode == Mode::Live {
                place.mode = Mode::Reading;
            }
        } else if image(&p) || f.reading.is_some() {
            place.mode = Mode::Reading;
        } else if !f.rich(&p) {
            place.mode = Mode::Source;
        } else if f.template().is_some() {
            if line.is_some() {
                place.mode = Mode::Source;
            } else if split && hit.is_none() && before.as_ref().is_some_and(|b| b.path == p) {
                place.mode = if place.mode == Mode::Source {
                    Mode::Live
                } else {
                    Mode::Source
                };
                place.x = 0.;
                place.offset = 0.;
            }
        } else if !untitled(&p) && place.mode != Mode::Source && t.len_bytes() > 0 {
            self.markdown_mode.apply(&mut place);
        }
        let restore = place.chapter.map(|unit| (unit, place.anchor, place.offset));
        place.chapter = f
            .reading
            .as_ref()
            .filter(|r| r.book.is_some())
            .map(|r| r.unit)
            .or_else(|| f.workbook.as_ref().map(|s| s.index));
        let mut pane = Pane::from(place, t);
        if split && f.schema.is_some() && pane.mode == Mode::Source {
            let pos = pane.cursor();
            pane.view.jump(t.byte_to_line(pos));
            pane.view.anchor = pos;
        }
        let reusable = matches!(f.analysis, Analysis::Markdown) && !image(&p);
        if let Some(line) = line {
            pane.jump(t, line.saturating_sub(f.first_line()));
        }
        if split && self.panes.len() == 1 {
            self.panes.push(pane);
            self.active = 1;
        } else if self.panes.is_empty() {
            self.panes.push(pane);
            self.active = 0;
        } else {
            if split {
                self.active = 1 - self.active;
            }
            let prev = self.pane_mut();
            if reusable && prev.mode == pane.mode && prev.path != p {
                pane.view.reuse_layouts(&mut prev.view);
            }
            pane.back = std::mem::take(&mut prev.back);
            pane.forward = std::mem::take(&mut prev.forward);
            if record && (prev.path != p || line.is_some()) {
                pane.back.push(prev.place());
                if pane.back.len() > 200 {
                    pane.back.remove(0);
                }
                pane.forward.clear();
            }
            *prev = pane;
        }
        if self.docs.get(&p).is_some_and(|d| d.pending_external_check) {
            self.check_external(&p);
        }
        if let Some(hit) = hit {
            self.follow_review_hit(*hit, false)
        }
        self.view_serial += 1;
        let shown = self.docs.get_mut(&p).unwrap();
        shown.last_shown = self.view_serial;
        shown.visits = shown.visits.saturating_add(1);
        if let Some((unit, byte, offset)) = restore
            && self.pane().chapter.is_some_and(|n| unit != n)
        {
            if self.sheet().is_some() {
                self.switch_sheet(unit, None);
            } else {
                self.visit_chapter(
                    unit,
                    reading::Destination {
                        range: byte..byte,
                        offset,
                        restore: true,
                        ..Default::default()
                    },
                );
            }
        }
        self.trim_inactive();
        self.sync_watch();
    }
    pub(super) fn close_pane(&mut self, index: usize) {
        if self.panes.len() != 2 || index > 1 {
            return;
        }
        self.dismiss();
        self.drag = None;
        let removed = self.panes.remove(index);
        if removed.path != self.panes[0].path {
            self.places.insert(removed.path.clone(), removed.place());
        }
        self.active = 0;
        self.view_serial += 1;
        self.trim_inactive();
    }
    pub(super) fn return_to(&mut self, forward: bool) {
        if self.panes.is_empty() {
            return;
        }
        let p = self.pane_mut();
        let from = p.place();
        let Some(to) = (if forward {
            p.forward.pop()
        } else {
            p.back.pop()
        }) else {
            return;
        };
        if forward {
            p.back.push(from)
        } else {
            p.forward.push(from)
        }
        let path = to.path.clone();
        if self.docs.contains_key(&path) {
            self.show_loaded(path, OpenAt::Restore(Box::new(to)), false, false);
        } else if !untitled(&path) && !compare::virtual_file(&path) && !log_view::is_log(&path) {
            self.open_id += 1;
            self.load_file(
                path,
                OpenAt::Restore(Box::new(to)),
                false,
                false,
                self.open_id,
            );
        }
    }
    pub(super) fn reveal_tab(&mut self, path: PathBuf) {
        if self.prompt_resume(&path) {
            return;
        }
        let Some(parent) = path.parent() else { return };
        self.docks.show(Side::Files);
        self.tree_focus = Some(parent.to_owned());
        let mut expand = vec![];
        for d in parent.ancestors() {
            if !self.dirs.contains_key(d) {
                expand.push(d.to_owned())
            }
            if self.roots.iter().any(|p| p == d) {
                break;
            }
        }
        if !self.roots.iter().any(|p| path.starts_with(p)) {
            expand.clear();
            self.add_root(parent.to_owned())
        }
        for dir in expand.into_iter().rev() {
            self.read_dir(dir)
        }
        self.docks.reveal = Some(path);
        self.scroll_to_revealed();
    }
    pub(super) fn scroll_to_revealed(&mut self) {
        if let Some(p) = &self.docks.reveal
            && let Some(index) = self.tree.locate(p, &self.dirs)
        {
            self.docks
                .tree_scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Center);
        }
    }
    pub(super) fn close_group(&mut self, target: &Path, action: &str) {
        let Some(at) = self.tabs.iter().position(|p| p == target) else {
            return;
        };
        if self.close_after_save.is_some() {
            self.message = "Saving…".into();
            return;
        }
        self.navigation.closing = self
            .tabs
            .iter()
            .enumerate()
            .rev()
            .filter_map(|(ix, p)| {
                let d = self.docs.get(p);
                if self.navigation.pins.contains(p) || d.is_some_and(|d| d.save.is_some()) {
                    return None;
                }
                let enabled = match action {
                    "others" => ix != at,
                    "right" => ix > at,
                    "clean" => !d.is_some_and(FileDoc::unsaved),
                    _ => false,
                };
                enabled.then(|| (p.clone(), d.map(|d| d.generation)))
            })
            .collect();
        self.next_close();
    }
    pub(super) fn next_close(&mut self) {
        while let Some((p, g)) = self.navigation.closing.pop_front() {
            if !self.tabs.contains(&p)
                || self.navigation.pins.contains(&p)
                || g.is_some_and(|g| self.docs.get(&p).is_none_or(|d| d.generation != g))
            {
                continue;
            }
            self.close(&p, false);
            if self.dialog.is_some() {
                return;
            }
        }
    }
    pub(super) fn close(&mut self, path: &Path, discard: bool) {
        if !self.tabs.iter().any(|p| p == path) {
            return;
        }
        self.enlarged = None;
        if let Some(d) = self.docs.get(path) {
            if d.save.is_some() || d.reading.as_ref().is_some_and(|r| r.saving) {
                self.message = "Saving…".into();
                return;
            }
            if d.unsaved() && !discard {
                if self.close_after_save.is_some() {
                    self.message = "Saving…".into();
                    return;
                }
                self.open_dialog(Dialog::Close(path.into()));
                return;
            }
        }
        self.ime = None;
        if self.close_after_save.as_deref() == Some(path) {
            self.close_after_save = None
        }
        if self
            .navigation
            .gutter
            .as_ref()
            .is_some_and(|g| g.path == path)
        {
            self.navigation.gutter = None;
        }
        let index = self.tabs.iter().position(|p| p == path).unwrap_or(0);
        if (discard
            || self
                .docs
                .get(path)
                .is_some_and(|d| d.drafted && !d.unsaved()))
            && !self.jobs.write(jobs::Write::Journal(path.into(), None))
        {
            self.message = "Save queue full; retry".into();
            return;
        }
        if path.is_absolute() && self.preview.as_deref() != Some(path) && !discard {
            if let Some(pane) = self.panes.iter().find(|p| p.path == path) {
                self.places.insert(path.to_owned(), pane.place());
            }
            self.navigation.closed.retain(|p| p != path);
            self.navigation.closed.insert(0, path.into());
            self.navigation.closed.truncate(32);
        }
        self.navigation.pins.remove(path);
        self.reclaim_after_close |= self.docs.len() >= 8
            || self
                .docs
                .get(path)
                .is_some_and(|d| d.buffer.text().len_bytes() >= 4 << 20);
        self.save_reading_position(path);
        if let Some(doc) = self.docs.remove(path) {
            let source = doc.log.as_ref().map_or(path, |log| log.source.as_path());
            self.release_remote_if_unused(source);
        }
        if self.preview.as_deref() == Some(path) {
            self.preview = None;
        }
        if self.places.len() > 512 {
            self.places.retain(|p, _| self.tabs.contains(p));
        }
        self.tabs.retain(|p| p != path);
        self.panes.retain(|p| p.path != path);
        self.active = self.active.min(self.panes.len().saturating_sub(1));
        if self.panes.is_empty()
            && let Some(next) = self
                .tabs
                .iter()
                .skip(index)
                .chain(self.tabs.iter().take(index).rev())
                .find(|p| !self.locked_tab(p))
                .cloned()
        {
            self.switch(next, None, false, false)
        }
        self.sync_watch();
        if self.docs.is_empty() {
            self.review.paths.invalidate();
            self.review.clear();
        }
    }
    pub(super) fn blank(&mut self) {
        self.new_document(None, "")
    }
    pub(super) fn new_document(&mut self, sample: Option<&'static str>, body: &str) {
        self.new_buffer(sample, Rope::from_str(body));
    }
    pub(super) fn open_copy(
        &mut self,
        version: ws::review::Version,
        name: &'static str,
        text: Rope,
        cx: &mut Context<Self>,
    ) {
        if self.panes.is_empty()
            || self.current().version() != version
            || self.ime.is_some()
            || self.palette.is_some()
            || self.dialog.is_some()
            || self.settings.row.is_some()
        {
            self.message = "Document changed".into();
            return;
        }
        let source = self.sheet().map(|m| m.view.clone());
        self.new_buffer(Some(name), text);
        let path = self.pane().path.clone();
        let d = self.docs.get_mut(&path).unwrap();
        if let Some(s) = &source {
            let mut template = s.template;
            if d.buffer.text().is_instance(&s.text) {
                d.doc = s.doc.clone();
                d.parse = ParseState::Ready;
                d.parsed = d.buffer.revision();
                d.cache_weight = s.bytes();
            } else {
                template.header = false;
                d.parse = ParseState::Deferred;
            }
            d.analysis = Analysis::Data(template);
            self.panes[self.active].mode = Mode::Live;
        }
        d.buffer.recovered();
        d.changed = Some(Instant::now());
        d.last_input = d.changed;
        let generation = d.generation;
        self.draft_timer(path, generation, cx);
        self.message = if name == "annotations.md" {
            "Annotation draft created. Save as a separate file."
        } else if source.is_some_and(|s|s.formulas>0) {
            "CSV draft contains cached values or formula text. Review before opening in a spreadsheet."
        } else {
            "Editable CSV copy. Save as a separate file."
        }
        .into();
    }
    pub(crate) fn note_beside(&mut self) {
        self.create_buffer(Some("notes.md"), Rope::new(), true)
    }
    fn new_buffer(&mut self, sample: Option<&'static str>, body: Rope) {
        self.create_buffer(sample, body, false)
    }
    fn create_buffer(&mut self, sample: Option<&'static str>, body: Rope, split: bool) {
        self.docks.close_drawers();
        self.new_id += 1;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let mut p = PathBuf::from(format!("{NEW}{}-{stamp}", self.new_id));
        if let Some(ext) = sample.and_then(|name| Path::new(name).extension()) {
            p.set_extension(ext);
        }
        self.serial += 1;
        let f = ws::Loaded {
            paged: false,
            path: p.clone(),
            len: body.len_bytes() as u64,
            rope: body,
            hash: [0; 32],
            readonly: false,
            bom: false,
            offset: 0,
        };
        let mut file = FileDoc::new(f, self.serial, &self.config);
        file.suggestion = sample;
        self.docs.insert(p.clone(), file);
        self.switch(p, None, split, true);
    }
    pub(super) fn may_quit(&mut self, cx: &mut Context<Self>) -> bool {
        if self.remote.attempt.is_some() {
            self.remote.cancel();
            cx.notify();
            return false;
        }
        if self.dialog.is_some() || self.save_all.is_some() {
            return false;
        }
        if self.check_value(commands::AfterValue::Quit, cx) {
            return false;
        }
        if self.review.applying
            || self.modules.busy
            || self.settings.pending > 0
            || self.tree_busy.is_some()
            || self
                .docs
                .values()
                .any(|d| d.save.is_some() || d.reading.as_ref().is_some_and(|r| r.saving))
        {
            self.message = "Saving…".into();
            cx.notify();
            return false;
        }
        if self.docs.values().any(FileDoc::unsaved) {
            self.open_dialog(Dialog::Quit);
            cx.notify();
            return false;
        }
        self.end_session(false, cx)
    }
}
