//! Transient inputs, candidate lists, navigation and query dispatch.
use super::*;
use gpui::ScrollStrategy;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    BookFind,
    ReadingUnit,
    Sheets,
    Cell,
    Comment,
    RunInput,
    Connect,
    Install(violet_modules::Kind),
    Value(data::Edit),
    Entry(ws::Action),
    Quick,
    Search,
    SearchOpen,
    SearchFolder,
    Batch,
    ProjectSymbols,
    PdfFind,
    PdfOutline,
    Workspaces,
    Examples,
    Commands,
    Schemas,
    Events(ws::review::Version),
    TraceDiff(ws::review::Version, ws::review::Version),
    Symbols,
    Complete(code::Completion),
    Find,
    Replace,
    Line,
}
impl Kind {
    pub fn review(self) -> bool {
        matches!(
            self,
            Self::Search
                | Self::SearchOpen
                | Self::SearchFolder
                | Self::Batch
                | Self::ProjectSymbols
        )
    }
    pub fn is_find(self) -> bool {
        matches!(self, Self::Find | Self::Replace)
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Install(_) => "Full path to .vmod",
            Self::RunInput => "Program input",
            Self::BookFind => "Search in book",
            Self::Sheets => "Sheets and arrays",
            Self::Cell => "Go to cell",
            Self::ReadingUnit => "Go to chapter or page",
            Self::Comment => "Comment",
            Self::Connect => "SSH workspace",
            Self::Value(_) => "Edit value",
            Self::Entry(ws::Action::NewFile) => "New file",
            Self::Entry(ws::Action::NewFolder) => "New folder",
            Self::Entry(ws::Action::CopyFile) => "Duplicate file",
            Self::Entry(_) => "Rename",
            Self::Quick => "Open file",
            Self::Search => "Search workspace",
            Self::SearchOpen => "Search open files",
            Self::Examples => "Open an example",
            Self::Workspaces => "Recent workspaces",
            Self::PdfFind => "Find PDF text",
            Self::PdfOutline => "PDF contents",
            Self::ProjectSymbols => "Workspace symbols",
            Self::Batch => "Replace in workspace",
            Self::SearchFolder => "Search folder",
            Self::Commands => "Command",
            Self::Schemas => "Trajectory schema",
            Self::TraceDiff(..) => "Compare by turn and role",
            Self::Events(..) => "Search messages or #event",
            Self::Symbols => "Go to symbol in file",
            Self::Complete(_) => "Complete local word",
            Self::Find => "Find",
            Self::Replace => "Replace",
            Self::Line => "Go to line",
        }
    }
}
#[derive(Clone)]
pub enum Choice {
    Chapter {
        unit: usize,
        range: Range<usize>,
        label: String,
    },
    Example(usize),
    Sheet(usize),
    Open(Hit),
    Schema(String, String),
    Command(&'static str, &'static str),
}
pub struct Palette {
    pub(crate) field_map: ui::FieldMap,
    pub message: Option<Box<trajectory::Body>>,
    pub annotation: Option<Box<reading::Draft>>,
    pub target: Option<PathBuf>,
    pub kind: Kind,
    pub fields: [Buffer; 4],
    pub sel: [Selection; 4],
    pub field: usize,
    pub index: usize,
    pub items: Vec<Choice>,
    pub events: Vec<u32>,
    quick_prefix: usize,
    pub busy: bool,
    pub note: String,
}
impl Palette {
    pub fn query(&self) -> String {
        self.fields[0].text().to_string()
    }
    pub fn select(&mut self, s: Selection) {
        self.sel[self.field] = s;
        if let Some(m) = &mut self.message {
            m.view.follow = true
        }
    }
    pub fn edit(&mut self, s: &str) {
        if self.kind == Kind::RunInput
            && s.len() + self.fields[0].text().len_bytes() - self.sel[0].range().len()
                > run::INPUT_LIMIT
        {
            self.note = "Input exceeds 8 KiB".into();
            return;
        }
        if self.kind == Kind::Comment
            && s.len() + self.fields[0].text().len_bytes() - self.sel[0].range().len()
                > reading::COMMENT_LIMIT
        {
            self.note = "Comment exceeds 16 KiB".into();
            return;
        }
        if let Some(body) = &mut self.message {
            let mut sel = vec![self.sel[0]];
            if s.len() + self.fields[0].text().len_bytes() - sel[0].range().len()
                > violet_document::data::trajectory::EDIT_LIMIT
            {
                self.note = "Use source for large messages".into();
                return;
            }
            self.note.clear();
            self.fields[0].replace(&mut sel, s);
            self.sel[0] = sel[0];
            body.view.follow = true;
            return;
        }
        if remote::address_edit(self, s) {
            return;
        }
        if matches!(self.kind, Kind::Value(_))
            && (s.contains(['\r', '\n', '\0'])
                || s.len() + self.fields[0].text().len_bytes() - self.sel[0].range().len()
                    > violet_document::data::EDIT_VALUE_LIMIT)
        {
            self.note = "Use source for long or multiline values".into();
            return;
        }
        self.note.clear();
        let mut sels = vec![self.sel[self.field]];
        self.fields[self.field].replace(&mut sels, &s.replace(['\n', '\r'], ""));
        self.sel[self.field] = sels[0];
    }
}
impl Violet {
    pub fn dismiss(&mut self) {
        self.settings.row = None;
        self.tree_menu = None;
        self.popup = None;
        self.search.stop();
        self.search_id += 1;
        self.palette = None;
        self.ime = None;
    }
    pub fn palette(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.show_palette(kind, None, cx);
    }
    pub(crate) fn search_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.show_palette(Kind::SearchFolder, Some(folder), cx);
    }
    fn show_palette(&mut self, kind: Kind, target: Option<PathBuf>, cx: &mut Context<Self>) {
        if kind.review() {
            self.review.target = self.review.preferred_target;
            self.begin_review(kind, target, cx);
            return;
        }
        let mut s = String::new();
        if let Kind::Complete(target) = kind {
            s = target.prefix(self.current());
        }
        if matches!(
            kind,
            Kind::Search
                | Kind::SearchOpen
                | Kind::SearchFolder
                | Kind::Find
                | Kind::BookFind
                | Kind::Replace
        ) && !self.panes.is_empty()
        {
            let r = self.pane().sel.last().unwrap().range();
            if !r.is_empty() && r.len() < 4096 {
                s = self.current().buffer.text().byte_slice(r).to_string();
            } else if kind.is_find() {
                s = self.find.query.clone()
            } else if kind == Kind::BookFind
                && let Some(r) = self.reading()
            {
                s = r.search.query.clone()
            }
        }
        self.palette = Some(Palette {
            field_map: Default::default(),
            message: None,
            annotation: None,
            target,
            kind,
            fields: std::array::from_fn(|i| {
                Buffer::new(if i == 0 {
                    Rope::from_str(&s)
                } else {
                    Rope::new()
                })
            }),
            sel: [
                Selection {
                    anchor: if matches!(kind, Kind::Connect | Kind::Complete(_)) {
                        s.len()
                    } else {
                        0
                    },
                    head: s.len(),
                },
                Selection::at(0),
                Selection::at(0),
                Selection::at(0),
            ],
            field: usize::from(kind == Kind::Replace && !s.is_empty()),
            index: 0,
            items: vec![],
            events: vec![],
            quick_prefix: 0,
            busy: false,
            note: String::new(),
        });
        self.update_query(cx);
    }
    pub(crate) fn restore_review_input(&mut self, kind: Kind, field: usize) {
        let q = &self.review.query;
        let values = [
            q.needle.as_str(),
            q.replacement.as_deref().unwrap_or_default(),
            &q.include,
            &q.exclude,
        ];
        self.palette = Some(Palette {
            field_map: Default::default(),
            message: None,
            annotation: None,
            target: self.review.folder.clone(),
            kind,
            fields: values.map(|s| Buffer::new(Rope::from_str(s))),
            sel: values.map(|s| Selection {
                anchor: 0,
                head: s.len(),
            }),
            field,
            index: 0,
            items: vec![],
            events: vec![],
            quick_prefix: 0,
            busy: false,
            note: String::new(),
        });
    }
    fn match_commands(&self, q: &str) -> Vec<Choice> {
        let term = q.trim_start_matches('>').trim().to_lowercase();
        COMMANDS
            .iter()
            .filter(|spec| {
                spec.id != "menu"
                    && spec.available(self)
                    && (spec.matches(&term)
                        || self.keys_label(spec.id).to_lowercase().contains(&term))
            })
            .map(|spec| Choice::Command(spec.id, spec.visible_label(self)))
            .collect()
    }
    pub fn update_query(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.palette else { return };
        self.search.stop();
        self.search_id += 1;
        let id = self.search_id;
        p.index = 0;
        p.items.clear();
        p.events.clear();
        p.quick_prefix = 0;
        p.note.clear();
        p.busy = false;
        self.query_scroll = Default::default();
        let q = p.query();
        if p.kind == Kind::Commands || (p.kind == Kind::Quick && q.starts_with('>')) {
            let items = self.match_commands(&q);
            self.palette.as_mut().unwrap().items = items;
            cx.notify();
            return;
        }
        match p.kind {
            Kind::Examples => p.items = examples::choices(&q),
            Kind::Workspaces => {
                p.items = ws::quick_hits(&[], self.navigation.recent_roots.iter(), &q)
                    .into_iter()
                    .map(Choice::Open)
                    .collect();
            }
            Kind::Sheets => {
                if let Some(m) = self
                    .panes
                    .get(self.active)
                    .and_then(|pane| self.docs[&pane.path].workbook.as_ref())
                {
                    p.items = m.choices(&q);
                }
            }
            Kind::BookFind => self.book_query(id, q, cx),
            Kind::Comment => (),
            Kind::PdfFind | Kind::PdfOutline => {
                let contents = p.kind == Kind::PdfOutline;
                self.pdf_query(id, contents, q);
            }
            Kind::Schemas => p.items = self.config.schema_choices(&q),
            Kind::TraceDiff(_, other) => {
                p.busy = true;
                self.trace_diff(other, id, q)
            }
            Kind::Events(..) => {
                p.busy = true;
                self.search_events(q, id);
            }
            Kind::Symbols | Kind::Complete(_) => {
                if let Some(pane) = self.panes.get(self.active) {
                    p.items = code::choices(&self.docs[&pane.path], &pane.path, p.kind, &q);
                }
            }
            Kind::Commands => unreachable!(),
            Kind::Line
            | Kind::ReadingUnit
            | Kind::Cell
            | Kind::Entry(_)
            | Kind::Connect
            | Kind::Install(_)
            | Kind::RunInput
            | Kind::Value(_) => {}
            Kind::Find | Kind::Replace => {
                if self.find.query != q {
                    self.find.query = q;
                    self.find.invalidate();
                }
                if !self.find.query.is_empty() {
                    self.start_search(SearchAction::List);
                }
            }
            Kind::SearchOpen
            | Kind::Search
            | Kind::SearchFolder
            | Kind::Batch
            | Kind::ProjectSymbols => {
                self.run_review(cx);
                return;
            }
            Kind::Quick => {
                let cache = self.review.paths.clone();
                if q.is_empty() {
                    p.items = self
                        .recent
                        .iter()
                        .filter(|p| !self.navigation.paused.blocks(p) || self.docs.contains_key(*p))
                        .chain(self.tabs.iter().filter(|p| {
                            !self.recent.contains(p)
                                && (!self.navigation.paused.blocks(p) || self.docs.contains_key(*p))
                                && !compare::virtual_file(p)
                                && !log_view::is_log(p)
                        }))
                        .map(|p| {
                            Choice::Open(Hit {
                                path: p.clone(),
                                line: 0,
                                label: filename(p),
                                score: 0,
                            })
                        })
                        .collect();
                    if p.items.is_empty() {
                        // A newly opened folder has no history yet. Show names
                        // already in the file tree, without starting a traversal.
                        p.items.extend(
                            self.roots
                                .iter()
                                .filter_map(|root| self.dirs.get(root).map(|dir| (root, dir)))
                                .flat_map(|(root, dir)| {
                                    dir.children
                                        .iter()
                                        .take(96)
                                        .filter(|e| !e.dir)
                                        .map(move |e| {
                                            Choice::Open(Hit {
                                                path: root.join(&e.name),
                                                line: 0,
                                                label: e.name.to_string_lossy().into_owned(),
                                                score: 0,
                                            })
                                        })
                                })
                                .take(24),
                        );
                    }
                    cx.notify();
                    return;
                }
                if !self.recent.is_empty() {
                    p.items = ws::quick_hits(
                        &self.roots,
                        self.recent
                            .iter()
                            .filter(|p| !self.navigation.paused.blocks(p)),
                        &q,
                    )
                    .into_iter()
                    .map(Choice::Open)
                    .collect();
                }
                let query = q.to_lowercase();
                for path in self.tabs.iter().filter(|p| untitled(p)).take(256) {
                    let label = self
                        .docs
                        .get(path)
                        .and_then(|d| d.suggestion)
                        .map(str::to_owned)
                        .unwrap_or_else(|| filename(path));
                    if label.to_lowercase().contains(&query)
                        || ("未命名".contains(&query) && label.starts_with("Untitled"))
                    {
                        p.items.push(Choice::Open(Hit {
                            path: path.clone(),
                            line: 0,
                            label,
                            score: 1,
                        }));
                    }
                }
                p.quick_prefix = p.items.len();
                let paused = self.navigation.paused.clone();
                let mut roots = p
                    .target
                    .as_ref()
                    .map_or_else(|| self.roots.clone(), |dir| vec![dir.clone()]);
                roots.retain(|r| !paused.blocks(r));
                self.search = Cancel::default();
                let token = self.search.clone();
                p.busy = true;
                let wait = cx.background_executor().timer(Duration::from_millis(28));
                cx.spawn(async move |this, cx| {
                    wait.await;
                    if token.stopped() {
                        return;
                    }
                    let _ = this.update(cx, |v, cx| {
                        if !v.jobs.files(
                            roots.iter().any(|p| ws::remote(p)),
                            false,
                            move |files, s| {
                                let result = cache.best(
                                    &mut files.excluding(paused),
                                    &roots,
                                    &q,
                                    &token,
                                    10_000,
                                );
                                if !token.stopped() {
                                    let hits = result.unwrap_or_else(|e| {
                                        let _ = s.send_blocking(Event::Message(e.to_string()));
                                        vec![]
                                    });
                                    let _ = s.send_blocking(Event::Hits(id, hits, true));
                                }
                            },
                        ) {
                            v.add_hits(id, vec![], true);
                            cx.notify();
                        }
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }
    pub fn add_hits(&mut self, id: u64, items: Vec<Hit>, done: bool) {
        if id != self.search_id {
            return;
        }
        if let Some(p) = &mut self.palette {
            p.busy = !done;
            let (recent, rest) = p.items.split_at(p.quick_prefix);
            let remaining = 10_000usize.saturating_sub(rest.len());
            let mut items = items;
            if !recent.is_empty() {
                items.retain(|h| {
                    !recent
                        .iter()
                        .any(|c| matches!(c, Choice::Open(r) if r.path == h.path))
                });
            }
            p.items
                .extend(items.into_iter().take(remaining).map(Choice::Open));
            if done && p.kind == Kind::Quick {
                let selected = p.items.get(p.index).and_then(|c| match c {
                    Choice::Open(h) if p.index > 0 => Some(h.path.clone()),
                    _ => None,
                });
                // Keep the instant recent order on ties. Once traversal
                // completes, a fuzzy recent match cannot hide an exact hit.
                p.items.sort_by_key(|h| {
                    if let Choice::Open(h) = h {
                        std::cmp::Reverse(h.score)
                    } else {
                        std::cmp::Reverse(0)
                    }
                });
                p.items.truncate(10_000);
                p.quick_prefix = 0;
                if let Some(path) = selected
                    && let Some(i) = p
                        .items
                        .iter()
                        .position(|c| matches!(c, Choice::Open(h) if h.path == path))
                {
                    p.index = i;
                    self.query_scroll.scroll_to_item(i, ScrollStrategy::Nearest);
                }
            }
        }
    }
    pub(crate) fn open_recent_workspace(&mut self, path: PathBuf) {
        if self.prompt_resume(&path) {
            return;
        }
        if path.is_dir() {
            let path = ws::canonicalize(&path).unwrap_or(path);
            self.dismiss();
            self.history = None;
            self.review.paths.invalidate();
            self.docks.show(Side::Files);
            self.tree_focus = Some(path.clone());
            if self.roots.contains(&path) {
                self.navigation.track(&path);
                self.read_dir(path)
            } else {
                self.add_resolved_root(path)
            }
        } else {
            self.message = "Directory unavailable".into()
        }
    }
    pub fn choose(&mut self, split: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.palette.as_ref() else {
            return;
        };
        if let Kind::Events(version) = p.kind {
            if let Some(&index) = p.events.get(p.index) {
                self.dismiss();
                self.choose_event(version, index as usize);
                cx.notify();
            }
            return;
        }
        if p.kind.is_find() {
            self.select_match(p.index);
            cx.notify();
            return;
        }
        if let Kind::Value(edit) = p.kind {
            self.commit_cell(edit, cx);
            cx.notify();
            return;
        }
        if p.kind == Kind::Comment {
            self.commit_note();
            cx.notify();
            return;
        }
        let q = p.query();
        match p.items.get(p.index).cloned() {
            Some(Choice::Chapter { .. }) => self.choose_book_match(),
            Some(Choice::Sheet(i)) => self.switch_sheet(i, None),
            None if p.kind == Kind::Cell => self.goto_cell(&q),
            None if p.kind == Kind::RunInput => self.send_input(q),
            Some(Choice::Example(ix)) => self.open_example(ix),
            Some(Choice::Schema(id, _)) => self.set_schema(&id, cx),
            None if matches!(p.kind, Kind::Install(_)) => {
                if let Kind::Install(kind) = p.kind {
                    let path = PathBuf::from(q.trim().trim_matches('"'));
                    self.change_module(kind, modules::Action::Install(path), cx);
                }
            }
            None if p.kind == Kind::Connect => self.submit_remote(cx),
            None if let Kind::Entry(action) = p.kind => {
                if let Some(path) = p.target.clone() {
                    self.apply_tree_action(action, path, &q);
                }
            }
            Some(Choice::Open(h)) => {
                if matches!(p.kind, Kind::PdfFind | Kind::PdfOutline) {
                    self.pdf_visit(h, w);
                    cx.notify();
                    return;
                }
                if let Kind::TraceDiff(a, b) = p.kind {
                    self.choose_comparison(a, b, h, cx);
                    return;
                }
                if let Kind::Complete(target) = p.kind {
                    self.apply_completion(target, h.label, cx);
                    return;
                }
                if p.kind == Kind::Workspaces {
                    self.dismiss();
                    self.open_recent_workspace(h.path);
                    cx.notify();
                    return;
                }
                let in_memory = p.kind == Kind::SearchOpen;
                self.dismiss();
                let line = (h.line > 0).then_some(h.line);
                if self.docs.contains_key(&h.path) {
                    self.open_resolved(h.path, line, split, false);
                } else if !in_memory {
                    self.open(h.path, line, split, false);
                }
            }
            Some(Choice::Command(id, _)) => self.command(id, w, cx),
            None if p.kind == Kind::Quick && !q.is_empty() && !q.starts_with('>') => {
                let (file, n) = ws::split_line(&q);
                let base = self
                    .roots
                    .iter()
                    .find(|p| !self.navigation.paused.blocks(p))
                    .cloned()
                    .unwrap_or_default();
                let Ok(path) = ws::resolve(&base, Path::new(file)) else {
                    return;
                };
                self.dismiss();
                self.open(path, (file != q).then_some(n), split, false)
            }
            None if p.kind == Kind::ReadingUnit => {
                self.goto_unit(&q, w);
            }
            None if p.kind == Kind::Line && !self.panes.is_empty() => {
                let first = self.current().first_line();
                let last = first + self.current().buffer.text().len_lines();
                if let Ok(line) = q.trim().parse::<usize>()
                    && line > first
                    && line <= last
                {
                    let path = self.pane().path.clone();
                    self.dismiss();
                    self.switch(path, Some(line), false, true);
                } else if let Some(p) = &mut self.palette {
                    p.note = "Enter a line number in the range shown.".into();
                    p.sel[0] = Selection {
                        anchor: 0,
                        head: q.len(),
                    };
                }
            }
            _ => {}
        }
        cx.notify();
    }
    pub fn cycle_result(&mut self, down: bool) {
        let n = self.result_count();
        if let Some(p) = &mut self.palette
            && n > 0
        {
            p.index = (p.index + if down { 1 } else { n - 1 }) % n;
            self.query_scroll
                .scroll_to_item(p.index, ScrollStrategy::Nearest);
        }
    }
}
