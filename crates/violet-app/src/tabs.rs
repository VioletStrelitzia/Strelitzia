//! Tab and split-pane lifecycle. Navigation only moves between resolved paths.
use super::*;
impl Violet {
    pub(super) fn switch(&mut self, p: PathBuf, line: Option<usize>, split: bool, record: bool) {
        if !self.docs.contains_key(&p) {
            if self.tabs.contains(&p) {
                self.open_resolved(p, line, split, false);
            }
            return;
        }
        self.show_loaded(p, line, split, record, None);
    }
    pub(super) fn show_loaded(
        &mut self,
        p: PathBuf,
        line: Option<usize>,
        split: bool,
        record: bool,
        destination: Option<Place>,
    ) {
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
                Place::new(p.clone(), rich, self.width, &self.config)
            });
        if matches!(f.analysis, Analysis::Mermaid) {
            if line.is_some()
                || !f.can_parse()
                || t.len_bytes() > violet_document::DIAGRAM_LIMIT
                || t.len_lines() > 193
                || t.len_bytes() == 0
            {
                place.mode = Mode::Source;
            } else if split && before.as_ref().is_some_and(|b| b.path == p) {
                place.mode = if place.mode == Mode::Source {
                    Mode::Reading
                } else {
                    Mode::Source
                };
            } else if place.mode == Mode::Live {
                place.mode = Mode::Reading;
            }
        } else if image(&p) {
            place.mode = Mode::Reading;
        } else if !f.rich(&p) {
            place.mode = Mode::Source;
        } else if f.template().is_some() {
            if line.is_some() {
                place.mode = Mode::Source;
            } else if split && before.as_ref().is_some_and(|b| b.path == p) {
                place.mode = if place.mode == Mode::Source {
                    Mode::Live
                } else {
                    Mode::Source
                };
                place.x = 0.;
                place.offset = 0.;
            }
        } else if !untitled(&p) && place.mode != Mode::Source {
            self.markdown_mode.apply(&mut place);
        }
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
        self.view_serial += 1;
        self.docs.get_mut(&p).unwrap().last_shown = self.view_serial;
        self.trim_inactive();
        self.sync_watch();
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
            self.show_loaded(path, None, false, false, Some(to));
        } else if !untitled(&path) && !compare::virtual_file(&path) && !log_view::is_log(&path) {
            self.places.insert(path.clone(), to);
            self.open_id += 1;
            self.load_file(path, None, false, false, self.open_id | (1 << 63));
        }
    }
    pub(super) fn close(&mut self, path: &Path, discard: bool) {
        self.enlarged = None;
        if let Some(d) = self.docs.get(path) {
            if d.save.is_some() {
                self.message = "Saving…".into();
                return;
            }
            if d.unsaved() && !discard {
                self.dialog = Some(Dialog::Close(path.into()));
                return;
            }
        }
        self.ime = None;
        self.close_after_save = None;
        if self
            .navigation
            .gutter
            .as_ref()
            .is_some_and(|g| g.path == path)
        {
            self.navigation.gutter = None;
        }
        let index = self.tabs.iter().position(|p| p == path).unwrap_or(0);
        if discard {
            self.jobs.write(jobs::Write::Journal(path.into(), None));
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
        self.docs.remove(path);
        if self.preview.as_deref() == Some(path) {
            self.preview = None;
        }
        if self.places.len() > 512 {
            self.places.retain(|p, _| self.tabs.contains(p));
        }
        self.tabs.retain(|p| p != path);
        self.panes.retain(|p| p.path != path);
        self.active = self.active.min(self.panes.len().saturating_sub(1));
        if self.panes.is_empty() && !self.tabs.is_empty() {
            let next = self.tabs[index.min(self.tabs.len() - 1)].clone();
            self.switch(next, None, false, false)
        }
        self.sync_watch();
        if self.docs.is_empty() {
            self.review.paths.invalidate();
            self.review.clear();
        }
    }
    pub(super) fn blank(&mut self) {
        self.new_id += 1;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let p = PathBuf::from(format!("{NEW}{}-{stamp}", self.new_id));
        self.serial += 1;
        let f = ws::Loaded {
            paged: false,
            path: p.clone(),
            rope: Rope::new(),
            hash: [0; 32],
            readonly: false,
            bom: false,
            len: 0,
            offset: 0,
        };
        self.docs
            .insert(p.clone(), FileDoc::new(f, self.serial, &self.config));
        self.switch(p, None, false, true);
    }
    pub(super) fn may_quit(&mut self, cx: &mut Context<Self>) -> bool {
        if self.modules.busy
            || self.settings.pending > 0
            || self.tree_busy.is_some()
            || self.docs.values().any(|d| d.save.is_some())
        {
            self.message = "Saving…".into();
            cx.notify();
            return false;
        }
        if self.docs.values().any(FileDoc::unsaved) {
            self.dialog = Some(Dialog::Quit);
            cx.notify();
            return false;
        }
        self.remember_session();
        true
    }
}
