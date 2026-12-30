//! Transient inputs, candidate lists, navigation and query dispatch.
use super::*;
use gpui::ScrollStrategy;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Connect,
    Value(data::Edit),
    Entry(ws::Action),
    Quick,
    Search,
    SearchOpen,
    SearchFolder,
    Commands,
    Schemas,
    Events(u64, u64),
    Symbols,
    Complete(code::Completion),
    Find,
    Replace,
    Line,
}
impl Kind {
    pub fn is_find(self) -> bool {
        matches!(self, Self::Find | Self::Replace)
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Connect => "SSH workspace",
            Self::Value(_) => "Edit value",
            Self::Entry(ws::Action::NewFile) => "New file",
            Self::Entry(ws::Action::NewFolder) => "New folder",
            Self::Entry(ws::Action::CopyFile) => "Duplicate file",
            Self::Entry(_) => "Rename",
            Self::Quick => "Open file",
            Self::Search => "Search workspace",
            Self::SearchOpen => "Search open files",
            Self::SearchFolder => "Search folder",
            Self::Commands => "Command",
            Self::Schemas => "Trajectory schema",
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
    Open(Hit),
    Schema(String, String),
    Command(&'static str, &'static str),
}
pub struct Palette {
    pub message: Option<Box<trajectory::Body>>,
    pub target: Option<PathBuf>,
    pub kind: Kind,
    pub fields: [Buffer; 2],
    pub sel: [Selection; 2],
    pub field: usize,
    pub index: usize,
    pub items: Vec<Choice>,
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
        let mut s = String::new();
        if kind == Kind::Connect {
            s = "ssh://".into()
        }
        if let Kind::Complete(target) = kind {
            s = target.prefix(self.current());
        }
        if matches!(
            kind,
            Kind::Search | Kind::SearchOpen | Kind::SearchFolder | Kind::Find | Kind::Replace
        ) && !self.panes.is_empty()
        {
            let r = self.pane().sel.last().unwrap().range();
            if !r.is_empty() && r.len() < 4096 {
                s = self.current().buffer.text().byte_slice(r).to_string();
            } else if kind.is_find() {
                s = self.find.query.clone()
            }
        }
        self.palette = Some(Palette {
            message: None,
            target,
            kind,
            fields: [Buffer::new(Rope::from_str(&s)), Buffer::new(Rope::new())],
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
            ],
            field: 0,
            index: 0,
            items: vec![],
            quick_prefix: 0,
            busy: false,
            note: String::new(),
        });
        self.update_query(cx);
    }
    pub fn update_query(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &mut self.palette else { return };
        self.search.stop();
        self.search_id += 1;
        let id = self.search_id;
        p.index = 0;
        p.items.clear();
        p.quick_prefix = 0;
        p.note.clear();
        p.busy = false;
        self.query_scroll = Default::default();
        let q = p.query();
        match p.kind {
            Kind::Schemas => p.items = self.config.schema_choices(&q),
            Kind::Events(..) => {
                p.busy = true;
                self.search_events(q, id);
            }
            Kind::Symbols | Kind::Complete(_) => {
                if let Some(pane) = self.panes.get(self.active) {
                    p.items = code::choices(&self.docs[&pane.path], &pane.path, p.kind, &q);
                }
            }
            Kind::Commands => {
                let q = q.to_lowercase();
                p.items = COMMANDS
                    .iter()
                    .filter(|(id, label, _)| {
                        id.contains(&q)
                            || (*id == "settings"
                                && "中文 english 配置 偏好设置 settings.toml".contains(&q))
                            || label.to_lowercase().contains(&q)
                            || crate::language::chinese(label).contains(&q)
                    })
                    .map(|(id, name, _)| Choice::Command(id, name))
                    .collect()
            }
            Kind::Line | Kind::Entry(_) | Kind::Connect | Kind::Value(_) => {}
            Kind::Find | Kind::Replace => {
                if self.find.query != q {
                    self.find.query = q;
                    self.find.invalidate();
                }
                if !self.find.query.is_empty() {
                    self.start_search(SearchAction::List);
                }
            }
            Kind::SearchOpen => {
                if !q.is_empty() {
                    p.busy = true;
                    self.search_open_files(q, id);
                }
            }
            Kind::Quick | Kind::Search | Kind::SearchFolder => {
                let full = p.kind != Kind::Quick;
                if q.is_empty() {
                    if !full {
                        p.items = self
                            .recent
                            .iter()
                            .chain(
                                self.tabs
                                    .iter()
                                    .filter(|p| !untitled(p) && !self.recent.contains(p)),
                            )
                            .map(|p| {
                                Choice::Open(Hit {
                                    path: p.clone(),
                                    line: 0,
                                    label: filename(p),
                                    score: 0,
                                })
                            })
                            .collect();
                    }
                    cx.notify();
                    return;
                }
                if !full && !self.recent.is_empty() {
                    p.items = ws::quick_hits(&self.roots, self.recent.iter(), &q)
                        .into_iter()
                        .map(Choice::Open)
                        .collect();
                    p.quick_prefix = p.items.len();
                }
                let roots = p
                    .target
                    .as_ref()
                    .map_or_else(|| self.roots.clone(), |dir| vec![dir.clone()]);
                self.search = Cancel::default();
                let token = self.search.clone();
                p.busy = true;
                let wait = cx.background_executor().timer(Duration::from_millis(70));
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
                                let result =
                                    ws::search_workspace(files, &roots, &q, full, &token, |hits| {
                                        let _ = s.send_blocking(Event::Hits(id, hits, false));
                                    });
                                if !token.stopped() {
                                    if let Err(e) = result {
                                        let _ = s.send_blocking(Event::Message(e.to_string()));
                                    }
                                    let _ = s.send_blocking(Event::Hits(id, vec![], true));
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
            let remaining = 10_000usize.saturating_sub(recent.len() + rest.len());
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
                p.items[p.quick_prefix..].sort_by_key(|h| {
                    if let Choice::Open(h) = h {
                        std::cmp::Reverse(h.score)
                    } else {
                        std::cmp::Reverse(0)
                    }
                });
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
    pub fn choose(&mut self, split: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.palette.as_ref() else {
            return;
        };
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
        let q = p.query();
        match p.items.get(p.index).cloned() {
            Some(Choice::Schema(id, _)) => self.set_schema(&id, cx),
            None if p.kind == Kind::Connect => match ws::remote_root(&q) {
                Ok(root) => {
                    self.dismiss();
                    self.sidebar = true;
                    self.side = Side::Files;
                    self.add_root(root);
                }
                Err(e) => self.palette.as_mut().unwrap().note = e.to_string(),
            },
            None if let Kind::Entry(action) = p.kind => {
                if let Some(path) = p.target.clone() {
                    self.apply_tree_action(action, path, &q);
                }
            }
            Some(Choice::Open(h)) => {
                if let Kind::Events(generation, revision) = p.kind {
                    self.dismiss();
                    if self.data_mode()
                        && self.current().generation == generation
                        && self.current().buffer.revision() == revision
                    {
                        self.trace_row(h.line.saturating_sub(1));
                    } else {
                        self.message = "Document changed".into();
                    }
                    cx.notify();
                    return;
                }
                if let Kind::Complete(target) = p.kind {
                    self.apply_completion(target, h.label, cx);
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
            None if p.kind == Kind::Quick && !q.is_empty() => {
                let (file, n) = ws::split_line(&q);
                let base = self.roots.first().cloned().unwrap_or_default();
                let Ok(path) = ws::resolve(&base, Path::new(file)) else {
                    return;
                };
                self.dismiss();
                self.open(path, Some(n), split, false)
            }
            None if p.kind == Kind::Line => {
                if let Ok(line) = q.parse::<usize>() {
                    let path = self.pane().path.clone();
                    self.dismiss();
                    let first = self.current().first_line();
                    if self.current().pages.is_some()
                        && (line <= first || line > first + self.current().lines)
                    {
                        self.message = "Line outside loaded pages".into();
                    } else {
                        self.switch(path, Some(line), false, true)
                    }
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
