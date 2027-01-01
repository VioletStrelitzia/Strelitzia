use super::*;
use async_channel::{Receiver, Sender, bounded};
use std::{
    collections::BTreeSet,
    sync::{OnceLock, mpsc},
    thread,
};
use violet_editor::Bitmap;
use ws::SaveOutcome;
mod edits;
mod initial;
mod loading;
mod markdown;
mod open;
mod pause;
mod project;
mod queue;
mod saving;
mod watch;
pub(super) use loading::Launch;
pub(super) use queue::Latest;
pub(super) use saving::{Save, Unconfirmed};

pub(super) struct History {
    pub root: PathBuf,
    pub page: usize,
    pub data: ws::HistoryPage,
    pub request: u64,
    pub cursors: std::collections::VecDeque<ws::HistoryCursor>,
    pub loading: bool,
}

pub(super) struct OpenRequest {
    id: u64,
    key: PathBuf,
    at: OpenAt,
    split: bool,
    preview: bool,
    resume_view: Option<u64>,
    prepared: Option<initial::Ticket>,
    reading: Option<Box<reading::Reading>>,
    workbook: Option<Box<sheets::Mount>>,
    sheet: usize,
}

impl OpenRequest {
    fn background(key: PathBuf, id: u64) -> Self {
        Self {
            key,
            id,
            at: OpenAt::Default,
            split: false,
            preview: false,
            resume_view: None,
            prepared: None,
            reading: None,
            workbook: None,
            sheet: 0,
        }
    }
}

type LoadResult = Result<(ws::Loaded, Option<(Rope, Digest)>), String>;
pub enum Event {
    DraftsFinished(Result<(), String>),
    Example(u64, Result<PathBuf, String>),
    Reading(Box<reading::Update>),
    Sheet(sheets::Update),
    Disconnected(String),
    Prompt(remote::askpass::Prompt),
    Connected(u64, Result<remote::ResultItem, String>),
    TraceAnalysis(trajectory::AnalysisResult),
    TraceMatches(u64, Result<Vec<u32>, &'static str>),
    FirstTrace(u64, PathBuf, Vec<String>),
    Formatted(format::ResultText),
    Module(violet_modules::Kind, bool, Result<(), String>),
    Tools(modules::Inventory),
    Package(u64, Result<modules::Package, String>),
    Bundle(Result<(), String>),
    RunCheck(Box<run::Check>),
    EditableCopy(ws::review::Version, &'static str, Rope),
    CellCopy(
        ws::review::Version,
        (violet_document::data::Cell, violet_document::data::Cell),
        bool,
        Result<Rope, String>,
    ),
    Inspection(Box<compare::ResultView>),
    Review(u64, review::Reply),
    Session(Option<session::Session>),
    Dropped(Vec<(PathBuf, bool)>, usize),
    History(u64, Result<ws::HistoryPage, String>),
    Typeset(tex::Update),
    Log(PathBuf, u64, Result<Option<ws::Tail>, String>),
    Page(PathBuf, u64, u64, usize, Result<ws::Loaded, String>),
    Tree(ws::Mutation, Result<(), String>),
    Refresh(PathBuf, u64, u64, Result<ws::Loaded, String>),
    Matches(find::SearchResult),
    Reload(PathBuf, u64, u64, Result<ws::Loaded, String>),
    Loaded(OpenRequest, LoadResult),
    Dir(PathBuf, Cancel, Vec<Entry>, bool),
    Parsed {
        path: PathBuf,
        token: Cancel,
        generation: u64,
        revision: u64,
        document: Arc<Document>,
        projection_unchanged: bool,
        refresh: Option<(u64, std::ops::Range<usize>)>,
        rebuild_us: u64,
    },
    Cooled(markdown::Cooled),
    Preview(markdown::Preview),
    Hits(u64, Vec<Hit>, bool),
    GitRoot(PathBuf, Option<PathBuf>),
    Git(PathBuf, Cancel, Option<Repo>),
    WatchReady,
    Saved(PathBuf, PathBuf, u64, u64, Result<SaveOutcome, String>),
    Settings(bool, Result<(), &'static str>),
    Verified(PathBuf, u64, Result<Digest, String>),
    External(PathBuf, u64, Digest, Option<Digest>),
    Media(Asset, Result<Bitmap, String>),
    DiagramTile(u64, tiles::Tile, Cancel, Result<Bitmap, String>),
    Message(String),
    Conflict(PathBuf, u64, Option<Digest>),
}
pub enum Write {
    FinishDrafts(Vec<PathBuf>),
    Settings(Option<settings::Change>),
    Journal(PathBuf, Option<(Rope, Digest)>),
    Save {
        src: PathBuf,
        dest: PathBuf,
        generation: u64,
        serial: u64,
        rope: Rope,
        bom: bool,
        expected: Option<Digest>,
    },
}
type Job = Box<dyn FnOnce(&Sender<Event>) + Send>;
type FileJob = Box<dyn FnOnce(&mut ws::Workspace, &Sender<Event>) + Send>;
type RemoteQueue = OnceLock<mpsc::SyncSender<FileJob>>;

#[derive(Default)]
pub(super) struct GitRefresh {
    discovering: HashMap<PathBuf, bool>,
    queued: BTreeSet<PathBuf>,
    running: HashMap<PathBuf, Cancel>,
    scheduled: bool,
    retries: u8,
}

fn child_environment(command: &mut std::process::Command) {
    #[cfg(target_os = "linux")]
    graphics::restore(command);
    #[cfg(not(target_os = "linux"))]
    let _ = command;
}

pub struct Jobs {
    pub out: Sender<Event>,
    inbox: watch::Inbox,
    high: OnceLock<queue::Queue>,
    low: OnceLock<queue::Queue>,
    writer: OnceLock<Sender<Write>>,
    remote: [RemoteQueue; 2],
    connections: OnceLock<ws::Workspace>,
}
impl Jobs {
    pub fn new() -> (Self, Receiver<Event>) {
        let (out, rx) = bounded(128);
        (
            Self {
                out,
                inbox: watch::Inbox::default(),
                high: OnceLock::new(),
                low: OnceLock::new(),
                writer: OnceLock::new(),
                remote: Default::default(),
                connections: OnceLock::new(),
            },
            rx,
        )
    }
    fn start_writer(&self) -> Sender<Write> {
        self.writer_in(ws::state_dir())
    }
    fn writer_in(&self, dir: PathBuf) -> Sender<Write> {
        let (writer, w) = bounded::<Write>(32);
        let send = self.out.clone();
        thread::Builder::new()
            .name("violet-writer".into())
            .spawn(move || {
                while let Ok(req) = w.recv_blocking() {
                    match req {
                        Write::FinishDrafts(paths) => {
                            // Ordered after all snapshots, including a large one still being
                            // written at the moment the user undoes the last edit.
                            let result = paths
                                .iter()
                                .try_for_each(|p| ws::journal(&dir, p, None))
                                .map_err(|e| e.to_string());
                            let _ = send.send_blocking(Event::DraftsFinished(result));
                        }
                        Write::Settings(change) => {
                            let open = change.is_none();
                            let result = settings::write(&config_path(), change);
                            let _ = send.send_blocking(Event::Settings(open, result));
                        }
                        Write::Journal(path, draft) => {
                            if let Err(e) =
                                ws::journal(&dir, &path, draft.as_ref().map(|(r, h)| (r, *h)))
                            {
                                let _ =
                                    send.send_blocking(Event::Message(format!("Recovery: {e}")));
                            }
                        }
                        Write::Save {
                            src,
                            dest,
                            generation,
                            serial,
                            rope,
                            bom,
                            expected,
                        } => {
                            let result = ws::Workspace::default()
                                .save(&dest, &rope, bom, expected)
                                .map_err(|e| e.to_string());
                            if result.is_ok() {
                                let _ = ws::journal(&dir, &src, None);
                            }
                            let _ = send
                                .send_blocking(Event::Saved(src, dest, generation, serial, result));
                        }
                    }
                }
            })
            .unwrap();
        writer
    }
    pub fn write(&self, job: Write) -> bool {
        if let Write::Save { ref dest, .. } = job
            && ws::remote(dest)
        {
            return self.files(true, true, move |fs, out| {
                let Write::Save {
                    src,
                    dest,
                    generation,
                    serial,
                    rope,
                    bom,
                    expected,
                } = job
                else {
                    unreachable!()
                };
                let result = fs
                    .save(&dest, &rope, bom, expected)
                    .map_err(|e| e.to_string());
                let _ = out.send_blocking(Event::Saved(src, dest, generation, serial, result));
            });
        }
        self.writer
            .get_or_init(|| self.start_writer())
            .try_send(job)
            .is_ok()
    }
    // No network worker, subprocess or runtime until the first remote task.
    pub fn files(
        &self,
        remote: bool,
        high: bool,
        job: impl FnOnce(&mut ws::Workspace, &Sender<Event>) + Send + 'static,
    ) -> bool {
        if !remote {
            return self.submit(high, move |out| {
                job(&mut ws::Workspace::new(child_environment), out)
            });
        }
        self.remote_queue(high).try_send(Box::new(job)).is_ok()
    }
    fn remote_queue(&self, high: bool) -> &mpsc::SyncSender<FileJob> {
        self.remote[high as usize].get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<FileJob>(24);
            let out = self.out.clone();
            let mut files = self
                .connections
                .get_or_init(|| {
                    let mut pool = ws::Workspace::new(child_environment);
                    let events = out.clone();
                    pool.on_disconnect(move |host| {
                        let _ = events.try_send(Event::Disconnected(host));
                    });
                    pool
                })
                .clone();
            thread::Builder::new()
                .name("violet-remote".into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        job(&mut files, &out)
                    }
                })
                .expect("remote worker");
            tx
        })
    }
    pub(super) fn input_started(&self) {
        if let Some(low) = self.low.get() {
            low.input()
        }
    }
    pub fn submit(&self, high: bool, job: impl FnOnce(&Sender<Event>) + Send + 'static) -> bool {
        self.enqueue(high, Box::new(job))
    }
    fn enqueue(&self, high: bool, job: Job) -> bool {
        let q = if high { &self.high } else { &self.low };
        q.get_or_init(|| queue::Queue::new(high))
            .submit(job, &self.out)
    }
}

impl Violet {
    pub(crate) fn composing_in(&self, path: &Path) -> bool {
        self.ime.is_some()
            && self.palette.is_none()
            && self.panes.get(self.active).is_some_and(|p| p.path == path)
    }

    // hygiene: allow-long(reason="One exhaustive event match routes worker results and coordinates UI invalidation. Workers live in jobs/ modules.")
    pub fn receive(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        // Inspect this latch even for unrelated events: the result channel
        // can be full when a workspace change is published.
        self.watch_if_pending(cx);
        // GPUI coalesces notifications within this update. A parse can be silent.
        if !matches!(
            event,
            Event::Parsed { .. }
                | Event::Cooled(_)
                | Event::Preview(_)
                | Event::Typeset(
                    tex::Update::Tile(..) | tex::Update::Neighbor(..) | tex::Update::Packed(_)
                )
                | Event::GitRoot(..)
                | Event::Git(..)
                | Event::Log(..)
                | Event::WatchReady
                | Event::Dir(..)
                | Event::External(..)
        ) {
            cx.notify();
        }
        match event {
            Event::DraftsFinished(result) => self.finish_quit(result, w, cx),
            Event::Reading(update) => self.reading_update(*update),
            Event::Sheet(update) => self.sheet_ready(update),
            Event::CellCopy(version, corners, csv, result) => {
                self.cells_ready(version, corners, csv, result, cx)
            }
            Event::Disconnected(host) => {
                self.remote.lost(host);
                self.message = "SSH disconnected".into()
            }
            Event::Prompt(question) => {
                self.ime = None;
                self.remote.question(question);
                w.notify_text_input_changed(&self.focus)
            }
            Event::Connected(id, result) => {
                self.remote_result(id, result, cx);
                w.notify_text_input_changed(&self.focus)
            }
            Event::Settings(open, result) => self.settings_written(open, result, w),
            Event::EditableCopy(version, name, text) => self.open_copy(version, name, text, cx),
            Event::RunCheck(check) => self.confirm_run(*check),
            Event::Tools(info) => {
                if info.id == self.modules.request {
                    self.modules.inventory = Some(info);
                }
            }
            Event::Bundle(result) => {
                self.modules.busy = false;
                self.modules.note = result
                    .err()
                    .unwrap_or_else(|| "Language modules installed".into());
                self.scan_tools();
            }
            Event::Package(id, result) => self.offer_package(id, result),
            Event::Module(kind, install, result) => self.module_ready(kind, install, result, cx),
            Event::FirstTrace(id, path, items) => {
                if self.open_id == id && self.panes.is_empty() {
                    self.first_trace = Some((path, items));
                }
            }
            Event::TraceAnalysis(report) => self.analysis_ready(report, cx),
            Event::Formatted(value) => self.formatted(value, cx),
            Event::Inspection(result) => self.show_inspection(*result),
            Event::Review(id, reply) => self.receive_review(id, reply, cx),
            Event::Session(session) => self.resume_session(session),
            Event::Example(serial, result) => {
                if serial == self.open_id && self.palette.is_none() && !self.drop_blocked() {
                    match result {
                        Ok(path) => self.open(path, None, false, false),
                        Err(e) => self.message = e,
                    }
                }
            }
            Event::Dropped(entries, skipped) => {
                if self.drop_blocked() {
                    return;
                }
                if self.editing_value() && !entries.is_empty() {
                    if self.palette.as_ref().is_some_and(|p| p.fields[0].dirty()) {
                        self.open_dialog(Dialog::PendingValue(commands::AfterValue::Drop(
                            entries, skipped,
                        )));
                        cx.notify();
                        return;
                    }
                    self.dismiss();
                }
                self.open_dropped(entries, skipped);
            }
            Event::History(request, result) => {
                if let Some(state) = self.history.as_mut().filter(|s| s.request == request) {
                    state.loading = false;
                    match result {
                        Ok(data) => state.data = data,
                        Err(e) => self.message = e,
                    }
                }
            }
            Event::Typeset(update) => self.typeset_result(update, w, cx),
            Event::Log(path, generation, result) => self.log_result(path, generation, result, cx),
            Event::Page(path, generation, id, index, result) => {
                self.page_ready(path, generation, id, index, result)
            }
            Event::Tree(change, result) => {
                let rename = change
                    .destination
                    .as_ref()
                    .filter(|dest| {
                        result.is_ok()
                            && change.action == ws::Action::Rename
                            && change.path.is_absolute()
                            && markdown(&change.path)
                            && markdown(dest)
                            && dest.is_file()
                    })
                    .map(|dest| navigation::Request::Rename(change.path.clone(), dest.clone()));
                self.finish_tree_action(change, result);
                self.review.paths.invalidate();
                if let Some(req) = rename
                    && self.palette.is_none()
                    && self.ime.is_none()
                {
                    self.navigate_notes(req, cx)
                }
            }
            Event::Refresh(path, generation, revision, result) => {
                // A preedit targets the current buffer but has not advanced its revision.
                let composing = self.composing_in(&path);
                if let Some(d) = self.docs.get_mut(&path)
                    && d.generation == generation
                {
                    if d.unsaved() || composing {
                        d.conflict = true;
                        self.message = "Changed on disk · local edits preserved".into();
                    } else if d.buffer.revision() == revision && d.save.is_none() {
                        self.receive(
                            Event::Loaded(
                                OpenRequest::background(path, 0),
                                result.map(|f| (f, None)),
                            ),
                            w,
                            cx,
                        )
                    }
                }
            }
            Event::Matches(result) => self.finish_search(result),
            Event::Reload(p, g, rev, result) => {
                if !self.composing_in(&p)
                    && self.docs.get(&p).is_some_and(|d| {
                        d.generation == g && d.buffer.revision() == rev && d.save.is_none()
                    })
                {
                    match result {
                        Err(e) => self.message = e,
                        Ok(f) => {
                            self.serial += 1;
                            self.jobs.write(Write::Journal(p.clone(), None));
                            self.docs
                                .insert(p.clone(), FileDoc::new(f, self.serial, &self.config));
                            for pane in &mut self.panes {
                                if pane.path == p {
                                    pane.view.invalidate();
                                    pane.view.jump(0);
                                    pane.sel = vec![Selection::at(0)];
                                    pane.highlight = None;
                                }
                            }
                            self.start_parse(&p);
                            self.message = "Reloaded".into();
                        }
                    }
                }
            }
            Event::Loaded(request, result) => self.receive_document(request, result),
            Event::Dir(p, token, entries, done) => {
                if token.stopped() {
                    return;
                }
                if let Some(dir) = self.dirs.get_mut(&p)
                    && dir.replace(entries, done)
                {
                    self.tree.rebuild(&self.roots, &self.dirs);
                    self.scroll_to_revealed();
                    if let Some(cache) = &self.chrome {
                        cache.folder_changed(cx);
                    } else {
                        cx.notify();
                    }
                }
            }
            Event::Preview(p) => self.install_preview(p, cx),
            Event::Cooled(c) => self.finish_cooling(c, cx),
            Event::Parsed {
                path,
                token,
                generation,
                revision,
                document,
                projection_unchanged,
                refresh,
                rebuild_us,
            } => {
                if self.first_trace.as_ref().is_some_and(|(p, _)| *p == path) {
                    self.first_trace = None
                }
                let visible = self.panes.iter().any(|pane| pane.path == path);
                let spare = (!visible).then(|| self.spare_cache());
                if let Some(d) = self.docs.get_mut(&path)
                    && !token.stopped()
                    && d.generation == generation
                    && revision == d.buffer.revision()
                {
                    let weight = if let Some(free) = spare {
                        let cost = document.reclaimable(d.buffer.text().len_bytes()).max(1);
                        if cost > free || cost > 8 << 20 {
                            d.parse = ParseState::Deferred;
                            return;
                        }
                        cost
                    } else {
                        0
                    };
                    d.parse = ParseState::Ready;
                    d.doc = document;
                    d.cache_weight = weight;
                    d.rebuild_us = rebuild_us;
                    if !projection_unchanged {
                        if let Some((previous, dirty)) = refresh
                            && d.parsed == previous
                        {
                            for pane in self.panes.iter_mut().filter(|p| p.path == path) {
                                pane.view
                                    .accept_local_parse(revision, previous, dirty.clone());
                            }
                        }
                        d.parsed += 1;
                    }
                    d.pending = Default::default();
                    if d.doc.hot_pages() != 0 {
                        self.queue_cooling(&path, cx);
                    }
                    if visible && (!projection_unchanged || self.composing_in(&path)) {
                        cx.notify();
                    }
                }
            }
            Event::DiagramTile(id, key, token, result) => {
                if self.enlarged.as_ref().is_some_and(|view| view.id == id) {
                    self.diagram_tiles.ready(key, token, result, w, "Diagram");
                }
            }
            Event::Media(key, b) => {
                self.assets.remove(&key);
                if let Err(e) = &b {
                    self.media_error = Some(e.clone());
                }
                self.cache.insert(key, b.ok(), w);
                self.trim_inactive();
            }
            Event::GitRoot(path, root) => {
                let Some(force) = self.git_refresh.discovering.remove(&path) else {
                    return;
                };
                if self.navigation.paused.blocks(&path) {
                    return;
                }
                if root.as_ref() != Some(&path) && self.repos.remove(&path).is_some() {
                    self.sync_watch();
                    cx.notify();
                }
                if let Some(root) = root
                    && !self.navigation.paused.intersects(&root)
                    && (force
                        || (!self.repos.contains_key(&root)
                            && !self.git_refresh.running.contains_key(&root)))
                {
                    self.git_refresh.queued.insert(root);
                    self.schedule_git(cx);
                }
            }
            Event::Git(p, token, r) => {
                if token.stopped() {
                    return;
                }
                self.git_refresh.running.remove(&p);
                if self.navigation.paused.intersects(&p) {
                    return;
                }
                self.schedule_git(cx);
                let relevant = self
                    .roots
                    .iter()
                    .any(|root| p.starts_with(root) || root.starts_with(&p))
                    || self.docs.keys().any(|d| d.starts_with(&p));
                if relevant && self.repos.get(&p) != r.as_ref() {
                    if self
                        .navigation
                        .gutter
                        .as_ref()
                        .is_some_and(|g| g.path.starts_with(&p))
                    {
                        self.navigation.gutter = None;
                    }
                    let membership_changed = r.is_none() || !self.repos.contains_key(&p);
                    if let Some(r) = r {
                        self.repos.insert(p, r);
                    } else {
                        self.repos.remove(&p);
                    }
                    if membership_changed {
                        self.sync_watch();
                    }
                    cx.notify();
                }
            }
            Event::WatchReady => {}
            Event::External(p, g, base, actual) => {
                let composing = self.composing_in(&p);
                if let Some(d) = self.docs.get_mut(&p)
                    && d.generation == g
                    && d.hash == base
                    && actual != Some(d.hash)
                {
                    if d.save.is_some() {
                        d.pending_external_check = true;
                    } else if d.unsaved() || composing || actual.is_none() {
                        cx.notify();
                        d.conflict = true;
                        self.message = if self.chinese() {
                            format!("{} 已在磁盘上更改", filename(&p))
                        } else {
                            format!("{} changed on disk", filename(&p))
                        };
                    } else {
                        cx.notify();
                        self.load_file(p, OpenAt::Default, false, false, 0)
                    }
                }
            }
            Event::Verified(path, g, result) => {
                self.verified(path.clone(), g, result, cx);
                self.saved_in_batch(&path, &path, g, w, cx)
            }
            Event::Saved(src, dest, g, serial, result) => {
                self.finish_save(src.clone(), dest.clone(), g, serial, result, cx);
                self.saved_in_batch(&src, &dest, g, w, cx)
            }
            Event::Conflict(p, g, actual) => {
                if self
                    .docs
                    .get(&p)
                    .is_some_and(|d| d.generation == g && d.conflict)
                {
                    self.message = "Conflict · local changes preserved".into();
                    self.open_dialog(Dialog::Conflict(p, actual))
                }
            }
            Event::TraceMatches(id, items) => self.receive_events(id, items),
            Event::Hits(id, items, done) => self.add_hits(id, items, done),
            Event::Message(s) => self.message = s,
        }
    }
}
