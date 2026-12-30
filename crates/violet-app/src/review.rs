//! One persistent, cancellable result set for workspace navigation and edits.
use super::*;
use commands::Kind;
use gpui::ScrollStrategy;
use ws::review::{
    ChangeSet, Location, OpenText, PathCache, Query, Report, SearchHit, Staged, Version,
};

pub enum Reply {
    Batch(Vec<SearchHit>),
    Complete(Result<Report, String>),
    Staged(Result<Vec<Staged>, String>),
}

#[derive(Clone, Copy)]
pub enum Row {
    File(usize),
    Hit(usize),
}

#[derive(Default)]
pub struct Review {
    pub query: Query,
    pub navigation: Option<navigation::Request>,
    pub folder: Option<PathBuf>,
    pub paths: PathCache,
    pub hits: Vec<SearchHit>,
    pub rows: Vec<Row>,
    pub selected: usize,
    pub checked: usize,
    pub groups: usize,
    pub scroll: UniformListScrollHandle,
    pub busy: bool,
    pub applying: bool,
    pub note: String,
    pub followed: Option<Version>,
    pub show_filters: bool,
    pub case_override: Option<bool>,
    pub ready: bool,
    pub token: Cancel,
    pub id: u64,
}
impl Review {
    pub fn clear(&mut self) {
        self.token.stop();
        self.token = Cancel::default();
        self.id += 1;
        self.busy = false;
        self.applying = false;
        self.ready = false;
        self.navigation = None;
        self.selected = 0;
        self.followed = None;
        self.checked = 0;
        self.groups = 0;
        self.note.clear();
        self.hits.clear();
        self.rows.clear();
        self.scroll = Default::default();
    }
    fn add(&mut self, hits: Vec<SearchHit>) {
        for hit in hits {
            let n = self.hits.len();
            if self
                .hits
                .last()
                .is_none_or(|h| h.location.source.path != hit.location.source.path)
            {
                self.rows.push(Row::File(n));
                self.groups += 1;
            }
            self.checked += usize::from(hit.checked);
            self.rows.push(Row::Hit(n));
            self.hits.push(hit);
        }
    }
    pub fn toggle(&mut self, index: Option<usize>, file: bool) {
        if self.applying {
            return;
        }
        let Some(hit) = index.and_then(|i| self.hits.get(i)) else {
            let on = self.checked == 0;
            for hit in &mut self.hits {
                hit.checked = on && hit.replacement.is_some();
            }
            self.recount();
            return;
        };
        let path = hit.location.source.path.clone();
        if file {
            let on = !self
                .hits
                .iter()
                .any(|h| h.location.source.path == path && h.checked);
            for hit in self
                .hits
                .iter_mut()
                .filter(|h| h.location.source.path == path)
            {
                hit.checked = on && hit.replacement.is_some();
            }
        } else if hit.replacement.is_some() {
            let h = &mut self.hits[index.unwrap()];
            h.checked = !h.checked;
        }
        self.recount();
    }
    fn recount(&mut self) {
        self.checked = self.hits.iter().filter(|h| h.checked).count();
    }
    pub(super) fn group_hits(&self) -> &[SearchHit] {
        let i = self.selected;
        let Some(hit) = self.hits.get(i) else {
            return &[];
        };
        let path = &hit.location.source.path;
        // File groups are contiguous, and ordered by original byte offset.
        let start = self.hits[..i].partition_point(|h| &h.location.source.path != path);
        let end = i + self.hits[i..].partition_point(|h| &h.location.source.path == path);
        &self.hits[start..end]
    }
    pub fn can_apply(&self) -> bool {
        self.ready && !self.busy && !self.applying && self.checked > 0
    }
    pub fn cycle(&mut self, down: bool) {
        let n = self.hits.len();
        if n == 0 {
            return;
        }
        self.selected = (self.selected + if down { 1 } else { n - 1 }) % n;
        let ix = self.rows.partition_point(|r| match r {
            Row::Hit(i) => *i < self.selected,
            Row::File(i) => *i <= self.selected,
        });
        self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
    }
}

impl FileDoc {
    pub fn version(&self) -> Version {
        Version {
            generation: self.generation,
            revision: self.buffer.revision(),
        }
    }
    fn snapshot_for_search(&self, path: &Path) -> OpenText {
        OpenText {
            text: self.buffer.text().clone(),
            version: self.version(),
            hash: self.hash,
            base_line: self.first_line(),
            dirty: self.unsaved(),
            writable: path.is_absolute()
                && !self.readonly
                && self.pages.is_none()
                && self.log.is_none()
                && !self.conflict
                && self.unknown.is_none()
                && self.save.is_none()
                && ws::archive_name(path).is_none(),
        }
    }
}

impl Violet {
    pub(super) fn review_mode(&self) -> bool {
        self.palette.as_ref().is_some_and(|p| p.kind.review())
    }
    pub(super) fn focus_review(&mut self, field: usize, cx: &mut Context<Self>) {
        if self.dialog.is_some() || self.settings.row.is_some() || self.review.applying {
            return;
        }
        if !self.review_mode() {
            self.dismiss();
            let mode = if matches!(
                self.review.navigation,
                Some(navigation::Request::Symbols(_, false))
            ) {
                Kind::ProjectSymbols
            } else if self.review.query.replacement.is_some() {
                Kind::Batch
            } else if self.review.query.only_open {
                Kind::SearchOpen
            } else if self.review.folder.is_some() {
                Kind::SearchFolder
            } else {
                Kind::Search
            };
            self.restore_review_input(mode, field);
        }
        self.ime = None;
        if let Some(p) = &mut self.palette {
            p.field = field
        }
        cx.notify();
    }
    pub(super) fn begin_review(
        &mut self,
        kind: Kind,
        target: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        // Moving from search to replace should never silently broaden a
        // folder search or replace a regular expression with the selected hit.
        let from_results = kind == Kind::Batch
            && self.docks.open
            && self.docks.side == Side::Review
            && self.review.navigation.is_none();
        self.docks.show(Side::Review);

        self.history = None;
        if kind == Kind::ProjectSymbols {
            self.review.query = Query::default()
        }
        if !from_results {
            self.review.folder = target;
            self.review.query.only_open = kind == Kind::SearchOpen;
        }
        if kind == Kind::Batch {
            self.review
                .query
                .replacement
                .get_or_insert_with(String::new);
        } else {
            self.review.query.replacement = None;
        }
        let selection = self.panes.get(self.active).and_then(|p| {
            let r = p.sel.last()?.range();
            if r.is_empty() || r.len() > 4096 || self.data_mode() {
                return None;
            }
            let value = self.current().buffer.text().byte_slice(r).to_string();
            (!value.contains(['\r', '\n'])).then_some(value)
        });
        if let Some(s) = selection
            && (!from_results || self.review.query.needle.is_empty())
        {
            self.review.query.needle = s
        }
        let field = usize::from(kind == Kind::Batch && !self.review.query.needle.is_empty());
        self.restore_review_input(kind, field);
        self.update_query(cx);
        cx.notify()
    }
    pub(super) fn change_search(
        &mut self,
        replacing: bool,
        only_open: bool,
        cx: &mut Context<Self>,
    ) {
        if self.review.applying {
            return;
        }
        if self.review.navigation.is_some() {
            self.begin_review(if replacing { Kind::Batch } else { Kind::Search }, None, cx);
            return;
        }
        self.dismiss();
        self.review.query.only_open = only_open;
        if only_open {
            self.review.folder = None;
        }
        let mode = if replacing {
            self.review
                .query
                .replacement
                .get_or_insert_with(String::new);
            Kind::Batch
        } else {
            self.review.query.replacement = None;
            if only_open {
                Kind::SearchOpen
            } else if self.review.folder.is_some() {
                Kind::SearchFolder
            } else {
                Kind::Search
            }
        };
        let focus = usize::from(replacing && !self.review.query.needle.is_empty());
        self.restore_review_input(mode, focus);
        self.update_query(cx);
    }
    pub(super) fn run_review(&mut self, cx: &mut Context<Self>) {
        let p = self.palette.as_ref().unwrap();
        let state = &mut self.review;
        state.clear();
        let symbols = p.kind == Kind::ProjectSymbols;
        if symbols {
            state.navigation = Some(navigation::Request::Symbols(p.query(), false))
        }
        let q = &mut state.query;
        q.needle = p.query();
        q.exact_case = state
            .case_override
            .unwrap_or_else(|| q.needle.chars().any(char::is_uppercase));
        q.replacement = (p.kind == Kind::Batch).then(|| p.fields[1].text().to_string());
        q.include = p.fields[2].text().to_string();
        q.exclude = p.fields[3].text().to_string();
        cx.notify();
        if q.needle.is_empty() && !symbols {
            return;
        }
        let id = state.id;
        let token = state.token.clone();
        let query = q.clone();
        let roots = if query.only_open {
            vec![]
        } else {
            state
                .folder
                .as_ref()
                .map_or_else(|| self.roots.clone(), |p| vec![p.clone()])
        };
        state.busy = true;
        let wait = cx.background_executor().timer(Duration::from_millis(60));
        cx.spawn(async move |this, cx| {
            wait.await;
            if token.stopped() {
                return;
            }
            let _ = this.update(cx, |v, cx| {
                let open = v.search_snapshots();
                if symbols {
                    let request = navigation::Request::Symbols(query.needle, false);
                    if !v.jobs.submit(false, move |out| {
                        let result = navigation::scan(&request, &roots, &open, &token, |items| {
                            let _ = out.send_blocking(Event::Review(id, Reply::Batch(items)));
                        })
                        .map_err(|e| e.to_string());
                        if !token.stopped() {
                            let _ = out.send_blocking(Event::Review(id, Reply::Complete(result)));
                        }
                    }) {
                        v.review.busy = false;
                        v.review.note = "Search queue busy".into();
                        cx.notify()
                    }
                    return;
                }
                if !v.jobs.files(
                    roots.iter().any(|p| ws::remote(p)),
                    false,
                    move |fs, out| {
                        if token.stopped() {
                            return;
                        }
                        let result = query
                            .compile()
                            .and_then(|q| {
                                q.run(fs, &roots, &open, &token, |items| {
                                    let _ =
                                        out.send_blocking(Event::Review(id, Reply::Batch(items)));
                                })
                            })
                            .map_err(|e| e.to_string());
                        if !token.stopped() {
                            let _ = out.send_blocking(Event::Review(id, Reply::Complete(result)));
                        }
                    },
                ) {
                    v.review.busy = false;
                    v.review.note = "Search queue busy".into();
                    cx.notify();
                }
            });
        })
        .detach()
    }
    pub(super) fn search_snapshots(&self) -> Vec<(PathBuf, OpenText)> {
        self.tabs
            .iter()
            .filter_map(|path| {
                let doc = self.docs.get(path)?;
                (!tex::is_pdf(path) && !image(path))
                    .then(|| (path.clone(), doc.snapshot_for_search(path)))
            })
            .collect()
    }
    pub(super) fn receive_review(&mut self, id: u64, reply: Reply, cx: &mut Context<Self>) {
        if id != self.review.id {
            return;
        }
        match reply {
            Reply::Batch(hits) => self.review.add(hits),
            Reply::Complete(res) => {
                self.review.busy = false;
                self.review.ready = res.is_ok();
                self.review.note = match res {
                    Err(e) => e,
                    Ok(r) if r.limited => "First 10,000 matches only".into(),
                    Ok(r) if r.skipped > 0 => format!("{} {}", self.tr("Skipped"), r.skipped),
                    Ok(_) => String::new(),
                };
                if let Some(navigation::Request::Link(ref original, _, _, split)) =
                    self.review.navigation
                {
                    if self
                        .panes
                        .get(self.active)
                        .is_none_or(|p| p.path != *original)
                        || self.ime.is_some()
                        || self.palette.is_some()
                    {
                        return;
                    }
                    if self.review.hits.len() == 1 {
                        self.jump_review(0, split);
                    } else if self.review.hits.is_empty() {
                        self.message = self.review.note.clone();
                    } else {
                        self.docks.show(Side::Review);
                    }
                }
                tracing::info!(
                    hits = self.review.hits.len(),
                    files = self.review.groups,
                    ready = self.review.ready,
                    "workspace results"
                );
            }
            Reply::Staged(res) => {
                self.review.applying = false;
                match res.and_then(|files| self.commit_review(files, cx)) {
                    Ok((n, count)) => {
                        if self.review_mode() {
                            self.dismiss()
                        }
                        self.review.clear();
                        self.review.note = if self.chinese() {
                            format!("已修改 {n} 个文件的 {count} 处，需手动保存")
                        } else {
                            format!("{count} changes in {n} files · save manually")
                        };
                        self.message = self.review.note.clone();
                        tracing::info!(n, count, "workspace applied");
                    }
                    Err(error) => {
                        self.review.note = error;
                        self.review.ready = false;
                    }
                }
            }
        }
    }
    pub(super) fn jump_review(&mut self, index: usize, split: bool) {
        if self.review.applying {
            return;
        }
        let Some(h) = self.review.hits.get(index) else {
            return;
        };
        self.review.selected = index;
        let loc = h.location.clone();
        if self.review_mode() {
            self.dismiss()
        }
        self.jump_location(loc, split);
    }
    pub(super) fn jump_location(&mut self, loc: Location, split: bool) {
        let path = &loc.source.path;
        if loc.source.version.is_some() && !self.docs.contains_key(path) {
            self.message = "Document closed · search again".into();
            return;
        }
        self.docks.close_drawers();
        self.review.followed = None;
        self.open_at(
            path.clone(),
            OpenAt::Search {
                hit: Box::new(loc),
                query: self.review.id,
                view: self.view_serial,
            },
            split,
            false,
        );
    }
    pub(super) fn follow_review_hit(&mut self, loc: Location, record: bool) {
        let previous = record.then(|| self.pane().place());
        if !self.select_location(loc) {
            return;
        }
        if let Some(prev) = previous.filter(|p| p.sel != self.pane().sel) {
            let pane = self.pane_mut();
            pane.back.push(prev);
            if pane.back.len() > 200 {
                pane.back.remove(0);
            }
            pane.forward.clear();
        }
        self.review.followed = Some(self.current().version());
        self.message.clear();
    }
    pub(super) fn review_position(&self) -> Option<(usize, usize)> {
        let v = self.review.followed?;
        let pane = self.panes.get(self.active)?;
        let i = self.review.selected;
        let loc = &self.review.hits.get(i)?.location;
        (v == self.current().version()
            && loc.source.path == pane.path
            && pane.highlight.as_ref() == Some(&loc.range))
        .then_some((i, self.review.hits.len()))
    }
    pub(super) fn repeat_review(&mut self, forward: bool) -> bool {
        let Some((i, n)) = self.review_position() else {
            return false;
        };
        let next = (i + if forward { 1 } else { n - 1 }) % n;
        self.jump_review(next, false);
        if let Some(row) = self
            .review
            .rows
            .iter()
            .position(|row| matches!(row,Row::Hit(ix) if *ix==next))
        {
            self.review
                .scroll
                .scroll_to_item(row, ScrollStrategy::Nearest);
        }
        true
    }
    // Local find and event results keep just ranges/indices in memory. Resolve
    // the shared versioned location only when the user follows a result.
    pub(super) fn active_location(
        &self,
        version: Option<Version>,
        range: Range<usize>,
    ) -> Option<Location> {
        let path = &self.panes.get(self.active)?.path;
        let doc = self.docs.get(path)?;
        let text = doc.buffer.text();
        if doc.version() != version? || text.get_byte_slice(range.clone()).is_none() {
            return None;
        }
        let line = text.byte_to_line(range.start);
        Some(Location {
            source: Arc::new(ws::review::Source {
                path: path.clone(),
                version,
                hash: doc.hash,
                disk: None,
                writable: false, // navigation only
            }),
            column: text.byte_to_char(range.start) - text.line_to_char(line) + 1,
            line: doc.first_line() + line + 1,
            range,
        })
    }
    pub(super) fn select_location(&mut self, loc: Location) -> bool {
        let src = &loc.source;
        let Some(pane) = self
            .panes
            .get_mut(self.active)
            .filter(|p| p.path == src.path)
        else {
            return false;
        };
        let doc = &self.docs[&src.path];
        if src
            .version
            .map_or(doc.hash != src.hash || doc.unsaved(), |v| {
                v != doc.version()
            })
            || doc
                .buffer
                .text()
                .get_byte_slice(loc.range.clone())
                .is_none()
        {
            self.message = "Document changed · search again".into();
            return false;
        }
        if pane.mode == Mode::Source || doc.template().is_none() {
            pane.view
                .jump(doc.buffer.text().byte_to_line(loc.range.start));
        }
        pane.sel = vec![Selection {
            anchor: loc.range.start,
            head: loc.range.end,
        }];
        pane.highlight = Some(loc.range);
        pane.view.follow = true;
        true
    }
    pub(super) fn apply_review(&mut self, cx: &mut Context<Self>) {
        if !self.review.can_apply() {
            return;
        }
        if self
            .review
            .query
            .replacement
            .as_ref()
            .is_some_and(String::is_empty)
            && self.review.navigation.is_none()
        {
            self.open_dialog(Dialog::EraseMatches(self.review.id, self.review.checked));
            cx.notify();
            return;
        }
        self.stage_selected(cx)
    }
    pub(super) fn stage_selected(&mut self, cx: &mut Context<Self>) {
        if !self.review.can_apply() {
            return;
        }
        let set = match ChangeSet::selected(&self.review.hits) {
            Ok(s) => s,
            Err(e) => {
                self.review.note = e.to_string();
                cx.notify();
                return;
            }
        };
        let open = set
            .paths()
            .filter_map(|p| {
                self.docs
                    .get(p)
                    .map(|d| (p.clone(), d.snapshot_for_search(p)))
            })
            .collect();
        let id = self.review.id;
        let stop = self.review.token.clone();
        self.review.applying = self.jobs.submit(true, move |out| {
            let result = set
                .stage(open, &ws::state_dir(), &stop)
                .map_err(|e| e.to_string());
            if !stop.stopped() {
                let _ = out.send_blocking(Event::Review(id, Reply::Staged(result)));
            }
        });
        if !self.review.applying {
            self.review.note = "File queue busy".into()
        }
        cx.notify();
    }
    fn commit_review(
        &mut self,
        mut files: Vec<Staged>,
        cx: &mut Context<Self>,
    ) -> Result<(usize, usize), String> {
        if self.ime.is_some()
            || self.tree_busy.is_some()
            || self.dialog.is_some()
            || self.settings.row.is_some()
        {
            return Err("Finish the current operation and search again".into());
        }
        // No events can interleave between this pass and commit. Nothing is
        // opened, saved, selected or pushed to history until all files pass.
        for f in &files {
            let same = match (self.docs.get(&f.path), f.version) {
                (None, None) => f.loaded.is_some(),
                (Some(doc), Some(version)) => {
                    doc.version() == version
                        && doc.hash == f.hash
                        && doc.buffer.accepts(&f.edit)
                        && doc.snapshot_for_search(&f.path).writable
                }
                _ => false,
            };
            if !same || self.pending_save_as.contains(&f.path) {
                return Err("Document changed · search again".into());
            }
        }
        let count = files.iter().map(|f| f.count).sum();
        let n = files.len();
        let first = files.first().ok_or("Nothing selected")?.path.clone();
        for f in files.drain(..) {
            let path = f.path;
            if let Some(loaded) = f.loaded {
                self.serial += 1;
                self.docs.insert(
                    path.clone(),
                    FileDoc::new(loaded, self.serial, &self.config),
                );
                if !self.tabs.contains(&path) {
                    self.tabs.push(path.clone())
                }
            }
            let active = self.panes.get(self.active).is_some_and(|p| p.path == path);
            let mut inactive = self
                .places
                .get(&path)
                .map_or_else(|| vec![Selection::at(0)], |p| p.sel.clone());
            let sel = if active {
                &mut self.panes[self.active].sel
            } else {
                &mut inactive
            };
            let changes = self
                .docs
                .get_mut(&path)
                .unwrap()
                .buffer
                .commit(sel, f.edit)
                .expect("validated batch");
            sel.truncate(1);
            self.edited_path(path, changes, false, cx);
        }
        self.switch(first, None, false, true);
        Ok((n, count))
    }
    pub(super) fn review_key(
        &mut self,
        key: &str,
        control: bool,
        shift: bool,
        alt: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.review_mode() {
            return false;
        }
        let p = self.palette.as_mut().unwrap();
        match key {
            "tab" => {
                let fields = match (p.kind == Kind::Batch, self.review.show_filters) {
                    (true, true) => &[0, 1, 2, 3][..],
                    (true, false) => &[0, 1],
                    (false, true) => &[0, 2, 3],
                    _ => &[0],
                };
                let ix = fields.iter().position(|&f| f == p.field).unwrap_or(0);
                p.field = fields[(ix + if shift { fields.len() - 1 } else { 1 }) % fields.len()];
            }
            "up" | "down" => self.review.cycle(key == "down"),
            "enter" if control && p.kind == Kind::Batch => self.apply_review(cx),
            "enter" => self.jump_review(self.review.selected, alt),
            "x" if alt => self.review.toggle(Some(self.review.selected), shift),
            "i" if alt => {
                self.review.show_filters = true;
                p.field = 2;
            }
            "e" if alt => {
                self.review.show_filters = true;
                p.field = 3;
            }
            "c" | "w" | "r" if alt => self.toggle_review(key, cx),
            "escape" if self.review.applying => self.review.clear(),
            _ => return false,
        }
        true
    }
    pub(super) fn toggle_review(&mut self, key: &str, cx: &mut Context<Self>) {
        self.focus_review(0, cx);
        if !self.review_mode() {
            return;
        }
        match key {
            "c" => self.review.case_override = Some(!self.review.query.exact_case),
            "w" => self.review.query.word ^= true,
            "r" => self.review.query.regex ^= true,
            _ => {}
        }
        self.update_query(cx)
    }
}
