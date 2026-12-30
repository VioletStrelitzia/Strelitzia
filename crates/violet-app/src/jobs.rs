use super::*;
use async_channel::{Receiver, Sender, bounded};
use std::{
    collections::BTreeSet,
    sync::{OnceLock, mpsc},
    thread,
};
use violet_editor::Bitmap;
use ws::SaveOutcome;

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
    line: Option<usize>,
    split: bool,
    preview: bool,
    resume_view: Option<u64>,
    prepared: Option<(violet_document::data::Template, Arc<Document>)>,
}

impl OpenRequest {
    fn background(key: PathBuf, id: u64) -> Self {
        Self {
            key,
            id,
            line: None,
            split: false,
            preview: false,
            resume_view: None,
            prepared: None,
        }
    }
}

pub enum Event {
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
    Loaded(
        OpenRequest,
        Result<(ws::Loaded, Option<(Rope, Digest)>), String>,
    ),
    Dir(PathBuf, Cancel, Vec<Entry>, bool),
    Parsed {
        path: PathBuf,
        token: Cancel,
        generation: u64,
        revision: u64,
        document: Arc<Document>,
        projection_unchanged: bool,
    },
    Hits(u64, Vec<Hit>, bool),
    GitRoot(PathBuf, Option<PathBuf>),
    Git(PathBuf, Option<Repo>),
    Changed(Vec<PathBuf>),
    Saved(PathBuf, PathBuf, u64, u64, Result<SaveOutcome, String>),
    Settings(bool, Result<(), &'static str>),
    Verified(PathBuf, u64, Result<Digest, String>),
    External(PathBuf, u64, Option<Digest>),
    Media(Asset, Result<Bitmap, String>),
    DiagramTile(u64, tiles::Tile, Result<Bitmap, String>),
    Message(String),
    Conflict(PathBuf, u64, Option<Digest>),
}
pub enum Write {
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
    discovering: HashSet<PathBuf>,
    queued: BTreeSet<PathBuf>,
    running: HashSet<PathBuf>,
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
    high: Sender<Job>,
    low: Sender<Job>,
    writer: OnceLock<Sender<Write>>,
    remote: [RemoteQueue; 2],
}
impl Jobs {
    pub fn new() -> (Self, Receiver<Event>) {
        let (out, rx) = bounded(128);
        let (high, h) = bounded::<Job>(64);
        let (low, l) = bounded::<Job>(64);
        for (i, q) in [h.clone(), h, l.clone(), l].into_iter().enumerate() {
            let send = out.clone();
            thread::Builder::new()
                .name(format!("violet-worker-{i}"))
                .stack_size(8 << 20)
                .spawn(move || {
                    while let Ok(job) = q.recv_blocking() {
                        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&send)))
                            .is_err()
                        {
                            let _ =
                                send.send_blocking(Event::Message("Background job failed".into()));
                        }
                    }
                })
                .unwrap();
        }
        (
            Self {
                out,
                high,
                low,
                writer: Default::default(),
                remote: Default::default(),
            },
            rx,
        )
    }
    fn start_writer(&self) -> Sender<Write> {
        let (writer, w) = bounded::<Write>(32);
        let send = self.out.clone();
        thread::Builder::new()
            .name("violet-writer".into())
            .spawn(move || {
                let dir = ws::state_dir();
                while let Ok(req) = w.recv_blocking() {
                    match req {
                        Write::Settings(change) => {
                            let result = settings::write(&config_path(), change);
                            let _ = send.send_blocking(Event::Settings(change.is_none(), result));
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
            return self.submit(high, move |out| job(&mut ws::Workspace::default(), out));
        }
        let queue = self.remote[high as usize].get_or_init(|| {
            let (tx, rx) = mpsc::sync_channel::<FileJob>(24);
            let out = self.out.clone();
            thread::Builder::new()
                .name("violet-remote".into())
                .spawn(move || {
                    while let Ok(first) = rx.recv() {
                        let mut files = ws::Workspace::new(child_environment);
                        first(&mut files, &out);
                        while let Ok(job) = rx.recv_timeout(Duration::from_secs(60)) {
                            job(&mut files, &out)
                        }
                    }
                })
                .expect("remote worker");
            tx
        });
        queue.try_send(Box::new(job)).is_ok()
    }
    pub fn submit(&self, high: bool, job: impl FnOnce(&Sender<Event>) + Send + 'static) -> bool {
        let q = if high { &self.high } else { &self.low };
        q.try_send(Box::new(job)).is_ok()
    }
}

impl Violet {
    pub fn recover_drafts(&mut self) {
        let resume = self.config.restore_session;
        let probe = self.config.trace_probe();
        self.jobs.submit(true, move |s| {
            let dir = ws::state_dir();
            for path in ws::drafts(&dir) {
                // Opening a draft must never silently reconnect to a remote host.
                if ws::remote(&path) || path.metadata().is_ok_and(|m| is_running_binary(&path, &m))
                {
                    continue;
                }
                let result = (|| -> anyhow::Result<_> {
                    let Some((text, hash)) = ws::restore(&dir, &path)? else {
                        return Ok(None);
                    };
                    let f = if untitled(&path) || !path.exists() {
                        ws::Loaded {
                            paged: false,
                            path: path.clone(),
                            rope: Rope::new(),
                            hash: [0; 32],
                            readonly: false,
                            bom: false,
                            len: 0,
                            offset: 0,
                        }
                    } else {
                        ws::load_document(&path, &probe)?
                    };
                    anyhow::ensure!(
                        !f.readonly,
                        "Original protected; draft retained in recovery directory"
                    );
                    if f.rope == text {
                        return Ok(None);
                    }
                    Ok(Some((f, Some((text, hash)))))
                })();
                match result {
                    Ok(Some(pair)) => {
                        let _ = s.send_blocking(Event::Loaded(
                            OpenRequest::background(path, u64::MAX),
                            Ok(pair),
                        ));
                    }
                    Err(e) => {
                        let _ = s.send_blocking(Event::Message(e.to_string()));
                    }
                    _ => {}
                }
            }
            if resume {
                let _ = s.send_blocking(Event::Session(session::Session::read(&dir)));
            }
        });
    }
    pub fn add_root(&mut self, p: PathBuf) {
        let p = if ws::remote(&p) {
            p
        } else {
            ws::canonicalize(&p).unwrap_or(p)
        };
        self.add_resolved_root(p);
    }
    pub(super) fn add_resolved_root(&mut self, p: PathBuf) {
        if self.roots.contains(&p) {
            return;
        }
        if self.tree_focus.is_none() {
            self.tree_focus = Some(p.clone());
        }
        self.roots.push(p.clone());
        self.read_dir(p);
    }
    pub fn read_dir(&mut self, p: PathBuf) {
        let refresh = self.dirs.contains_key(&p);
        let token = Cancel::default();
        let path = p.clone();
        let worker = token.clone();
        if !self.jobs.files(ws::remote(&path), true, move |fs, s| {
            let mut all = Vec::new();
            let by_name =
                |a: &Entry, b: &Entry| b.dir.cmp(&a.dir).then_with(|| a.name.cmp(&b.name));
            if let Err(e) = fs.children(&path, &worker, |mut items| {
                if !refresh && all.is_empty() && (items.len() >= 256 || ws::remote(&path)) {
                    items.sort_unstable_by(by_name);
                    let _ = s.send_blocking(Event::Dir(
                        path.clone(),
                        worker.clone(),
                        items.clone(),
                        false,
                    ));
                }
                all.extend(items);
            }) {
                if !worker.stopped() {
                    let _ = s.send_blocking(Event::Message(format!("{}: {e}", filename(&path))));
                }
            }
            if worker.stopped() {
                return;
            }
            all.sort_unstable_by(by_name);
            let _ = s.send_blocking(Event::Dir(path, worker, all, true));
        }) {
            self.message = "Folder queue busy".into();
            return;
        }
        if let Some(folder) = self.dirs.get_mut(&p) {
            folder.token.stop();
            folder.token = token;
            folder.loading = true;
        } else {
            self.dirs.insert(
                p.clone(),
                Folder {
                    token,
                    children: vec![],
                    loading: true,
                },
            );
            self.sync_watch();
            self.tree.rebuild(&self.roots, &self.dirs);
        }
        self.refresh_git(p);
    }
    pub fn toggle_dir(&mut self, p: PathBuf) {
        if self.dirs.contains_key(&p) {
            self.dirs.retain(|k, v| {
                if k.starts_with(&p) {
                    v.token.stop();
                    false
                } else {
                    true
                }
            });
            self.sync_watch();
            self.tree.rebuild(&self.roots, &self.dirs);
        } else {
            self.read_dir(p)
        }
    }
    pub fn show_history(&mut self, root: PathBuf, page: usize) {
        let cursor = if page == 0 {
            ws::HistoryCursor::default()
        } else {
            let Some(state) = self.history.as_ref().filter(|s| s.root == root) else {
                return;
            };
            let Some(cursor) = state
                .cursors
                .iter()
                .chain(&state.data.next)
                .find(|c| c.page == page)
            else {
                return;
            };
            cursor.clone()
        };
        let start = cursor.clone();
        let remote = ws::remote(&root);
        self.serial += 1;
        let request = self.serial;
        let path = root.clone();
        if self.jobs.files(remote, false, move |_, out| {
            let mut cmd = std::process::Command::new(if remote { "ssh" } else { "git" });
            child_environment(&mut cmd);
            let result = ws::history(&path, cmd, start).map_err(|e| e.to_string());
            let _ = out.send_blocking(Event::History(request, result));
        }) {
            self.side = Side::History;
            let mut cursors = self
                .history
                .take()
                .filter(|s| s.root == root && page != 0)
                .map(|s| s.cursors)
                .unwrap_or_default();
            cursors.retain(|c| c.page < page);
            if cursors.len() == 64 {
                cursors.pop_front();
            }
            cursors.push_back(cursor);
            self.history = Some(History {
                root,
                page,
                data: Default::default(),
                request,
                cursors,
                loading: true,
            });
        } else {
            self.message = "Git queue busy".into()
        }
    }
    pub fn refresh_git(&mut self, path: PathBuf) {
        let remote = ws::remote(&path);
        if remote && self.side != Side::Git {
            return;
        }
        if !self.git_refresh.discovering.insert(path.clone()) {
            return;
        }
        let key = path.clone();
        if !self.jobs.submit(false, move |s| {
            let root = if remote {
                Some(path.clone())
            } else {
                ws::repo_root(&path)
            };
            let _ = s.send_blocking(Event::GitRoot(path, root));
        }) {
            self.git_refresh.discovering.remove(&key);
        }
    }
    fn schedule_git(&mut self, cx: &mut Context<Self>) {
        if self.git_refresh.scheduled || self.git_refresh.queued.is_empty() {
            return;
        }
        self.git_refresh.scheduled = true;
        let delay = 40 << self.git_refresh.retries;
        let timer = cx.background_executor().timer(Duration::from_millis(delay));
        cx.spawn(async move |this, cx| {
            timer.await;
            let _ = this.update(cx, |v, cx| {
                v.flush_git();
                // If both job queues are busy, back off and let the next refresh
                // trigger retry after the last attempt instead of spinning forever.
                if v.git_refresh.running.is_empty()
                    && !v.git_refresh.queued.is_empty()
                    && v.git_refresh.retries < 5
                {
                    v.git_refresh.retries += 1;
                    v.schedule_git(cx);
                } else {
                    v.git_refresh.retries = 0;
                }
            });
        })
        .detach();
    }
    fn flush_git(&mut self) {
        self.git_refresh.scheduled = false;
        // Window creation can split the initial directory results across
        // several event-loop turns. Coalesce them before starting any status
        // command. The existing retry timer bounds the wait for a slow path.
        if !self.git_refresh.discovering.is_empty()
            && self.git_refresh.running.is_empty()
            && self.git_refresh.retries < 2
        {
            return;
        }
        for root in std::mem::take(&mut self.git_refresh.queued) {
            let remote = ws::remote(&root);
            if remote && self.side != Side::Git {
                continue;
            }
            // A change during a status command needs exactly one follow-up query.
            if !self.git_refresh.running.insert(root.clone()) {
                self.git_refresh.queued.insert(root);
                continue;
            }
            let path = root.clone();
            if !self.jobs.files(remote, false, move |_, s| {
                let mut command = std::process::Command::new(if remote { "ssh" } else { "git" });
                child_environment(&mut command);
                let result = ws::git_status(&path, command).ok();
                let _ = s.send_blocking(Event::Git(path, result));
            }) {
                self.git_refresh.running.remove(&root);
                self.git_refresh.queued.insert(root);
            }
        }
    }
    pub fn repo(&self, p: &Path) -> Option<&Repo> {
        p.ancestors().find_map(|ancestor| self.repos.get(ancestor))
    }
    pub fn sync_watch(&mut self) {
        let Some(w) = &mut self.watcher else { return };
        let mut needed: HashSet<_> = self.dirs.keys().cloned().collect();
        needed.extend(
            self.docs
                .keys()
                .filter_map(|p| p.parent().map(Path::to_owned)),
        );
        needed.extend(self.repos.keys().map(|p| p.join(".git")));
        needed.extend(
            self.docs
                .values()
                .filter_map(|d| d.log.as_ref()?.source.parent().map(Path::to_owned)),
        );
        needed.retain(|p| p.is_absolute());
        let previous = std::mem::take(&mut self.watched);
        let mut active = HashSet::with_capacity(needed.len());
        for path in previous.difference(&needed) {
            if let Err(error) = ws::subscribe(w, path, false) {
                tracing::warn!(path = %path.display(), %error, "Failed to remove file watch");
                active.insert(path.clone());
            }
        }
        for path in needed {
            if previous.contains(&path) {
                active.insert(path);
            } else if let Err(error) = ws::subscribe(w, &path, true) {
                tracing::warn!(path = %path.display(), %error, "Failed to add file watch");
            } else {
                active.insert(path);
            }
        }
        self.watched = active;
    }
    pub(super) fn check_external(&mut self, path: &Path) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        let generation = doc.generation;
        let p = path.to_owned();
        doc.check_on_show = !self.jobs.files(ws::remote(&p), true, move |fs, s| {
            let hash = fs.fingerprint(&p).ok();
            let _ = s.send_blocking(Event::External(p, generation, hash));
        });
    }
    fn flush_watch(&mut self, cx: &mut Context<Self>) {
        let paths = std::mem::take(&mut self.pending_paths);
        let all = paths.contains(Path::new(""));
        let mut dirs = BTreeSet::new();
        let mut git = BTreeSet::new();
        for p in &paths {
            if let Some(parent) = p.parent()
                && self.dirs.contains_key(parent)
            {
                dirs.insert(parent.to_owned());
            }
            if let Some(r) = self.repo(p) {
                git.insert(r.root.clone());
            }
        }
        if all {
            dirs.extend(self.dirs.keys().cloned())
        }
        for p in dirs {
            self.read_dir(p)
        }
        for p in git {
            self.refresh_git(p)
        }
        let mut check = Vec::new();
        let following: HashSet<_> = self
            .docs
            .values()
            .filter_map(|d| d.log.as_ref().map(|l| l.source.clone()))
            .collect();
        let chinese = self.chinese();
        for (p, d) in &mut self.docs {
            if d.pages.is_some() && p.is_absolute() && paths.contains(p) {
                d.conflict = true;
                self.message = if chinese {
                    format!("{} 已更改，请重新加载", filename(p))
                } else {
                    format!("{} changed · reload to continue", filename(p))
                };
            }
            if !untitled(p)
                && !tex::is_pdf(p)
                && d.log.is_none()
                && d.unknown.is_none()
                && !d.saving
                && d.pages.is_none()
                && (all || paths.contains(p))
            {
                if !all
                    && !d.unsaved()
                    && following.contains(p)
                    && !self.panes.iter().any(|pane| pane.path == *p)
                {
                    d.check_on_show = true;
                } else {
                    check.push(p.clone());
                }
            }
        }
        for path in check {
            self.check_external(&path);
        }
        self.wake_logs(&paths, cx);
    }
    pub fn open(&mut self, p: PathBuf, line: Option<usize>, split: bool, preview: bool) {
        let (p, line) = if line.is_none()
            && !ws::remote(&p)
            && let Some((file, n)) = line_target(&p)
            && !p.exists()
        {
            (file.to_owned(), Some(n))
        } else {
            (p, line)
        };
        let path = if ws::remote(&p) {
            p
        } else {
            ws::canonicalize(&p).unwrap_or(p)
        };
        self.open_resolved(path, line, split, preview);
    }
    pub(super) fn open_resolved(
        &mut self,
        path: PathBuf,
        line: Option<usize>,
        split: bool,
        preview: bool,
    ) {
        if self.pending_save_as.contains(&path) {
            self.message = "File operation in progress".into();
            return;
        }
        self.open_id += 1;
        if self.docs.contains_key(&path) {
            if !preview && self.preview.as_ref() == Some(&path) {
                self.preview = None;
            }
            self.switch(path, line, split, true);
            return;
        }
        self.load_file(path, line, split, preview, None, self.open_id);
    }
    pub(super) fn drop_paths(
        &mut self,
        input: &gpui::ExternalPaths,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some()
            || self.settings.row.is_some()
            || self.palette.as_ref().is_some_and(|p| p.message.is_some())
            || self.ime.is_some()
            || self.tree_busy.is_some()
            || self.enlarged.is_some()
        {
            return;
        }
        if input.paths().len() > 32 {
            self.message = "Drop up to 32 items at a time".into();
        } else {
            self.dismiss();
            self.focus.focus(w, cx);
            let paths = input.paths().to_vec();
            if !self.jobs.submit(true, move |events| {
                let mut entries = Vec::new();
                let mut skipped = 0;
                for path in paths {
                    let item = path
                        .is_absolute()
                        .then(|| ws::canonicalize(&path).ok())
                        .flatten()
                        .and_then(|path| {
                            let meta = path.metadata().ok()?;
                            (meta.is_dir() || meta.is_file()).then_some((path, meta.is_dir()))
                        });
                    match item {
                        Some(item) if !entries.contains(&item) => entries.push(item),
                        None => skipped += 1,
                        _ => (),
                    }
                }
                let _ = events.send_blocking(Event::Dropped(entries, skipped));
            }) {
                self.message = "File queue busy".into();
            }
        }
        cx.notify();
    }
    pub fn load_file(
        &mut self,
        p: PathBuf,
        line: Option<usize>,
        split: bool,
        preview: bool,
        initial: Option<violet_document::data::Template>,
        id: u64,
    ) {
        let background = id == 0;
        let path = p.clone();
        if !background {
            self.message = if self.chinese() {
                format!("正在打开 {}…", filename(&p))
            } else {
                format!("Opening {}…", filename(&p))
            };
        }
        let base_generation = self
            .docs
            .get(&p)
            .map(|d| (d.generation, d.buffer.revision()));
        let resume_view =
            (base_generation.is_none() && self.tabs.contains(&p)).then_some(self.view_serial);
        let preview = preview && resume_view.is_none();
        let probe = self.config.trace_probe();
        let token = Cancel::default();
        if preview {
            self.preview_load.stop();
            self.preview_load = token.clone();
        }
        if !self.jobs.files(ws::remote(&path), true, move |fs, s| {
            let result = (|| -> anyhow::Result<_> {
                let f = if tex::is_pdf(&path) {
                    anyhow::ensure!(path.is_absolute() && path.is_file(), "Select a local PDF");
                    ws::Loaded {
                        paged: false,
                        path: path.clone(),
                        rope: Rope::new(),
                        hash: [0; 32],
                        readonly: true,
                        len: 0,
                        bom: false,
                        offset: 0,
                    }
                } else if image(&path) {
                    let label = "![](<violet-current-image>)";
                    let mut f = ws::Loaded {
                        paged: false,
                        path: path.clone(),
                        rope: Rope::from_str(label),
                        hash: [0; 32],
                        readonly: true,
                        len: 0,
                        bom: false,
                        offset: 0,
                    };
                    f.hash = fs.fingerprint(&path)?;
                    f
                } else {
                    fs.load_document(&path, &token, &probe)?
                };
                let draft = if background || f.readonly {
                    None
                } else {
                    ws::restore(&ws::state_dir(), &f.path)?
                };
                Ok((f, draft))
            })()
            .map_err(|e| e.to_string());
            if let Some((generation, revision)) = base_generation
                && id == 0
            {
                let _ = s.send_blocking(Event::Refresh(
                    path,
                    generation,
                    revision,
                    result.map(|pair| pair.0),
                ));
            } else {
                let prepared = initial.and_then(|template| {
                    let (f, draft) = result.as_ref().ok()?;
                    if draft.is_some()
                        || f.len == 0
                        || f.len > ANALYSIS_LIMIT as u64
                        || f.rope.len_bytes() > ANALYSIS_LIMIT
                        || token.stopped()
                    {
                        return None;
                    }
                    let now = Instant::now();
                    let doc =
                        Document::for_template(template, &f.rope, None, true, || token.stopped());
                    tracing::info!(
                        elapsed_us = now.elapsed().as_micros(),
                        "initial data indexed"
                    );
                    Some((template, Arc::new(doc)))
                });
                let request = OpenRequest {
                    id,
                    key: path,
                    line,
                    split,
                    preview,
                    resume_view,
                    prepared,
                };
                let _ = s.send_blocking(Event::Loaded(request, result));
            }
        }) {
            self.message = "File queue busy".into()
        }
    }
    /// Only after explicit sequential navigation. Never open a dormant tab,
    /// touch the filesystem, or displace a cached document for a prediction.
    pub(super) fn prepare_neighbor(&mut self, index: usize, cx: &mut Context<Self>) {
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
                    && v.jobs.low.is_empty()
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

    pub(super) fn start_parse(&mut self, path: &Path) {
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
        let pending = file.pending.clone();
        let token = Cancel::default();
        file.parse = ParseState::Running(token.clone());
        if !self.jobs.submit(!speculative, move |events| {
            if token.stopped() {
                return;
            }
            let mut projection_unchanged = false;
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
                Analysis::Markdown => {
                    let update = previous.update_markdown(&text, &pending, || token.stopped());
                    projection_unchanged = update.projection_unchanged;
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
    fn debounce_parse(&mut self, path: &Path, cx: &mut Context<Self>) {
        let file = self.docs.get_mut(path).unwrap();
        let generation = file.generation;
        let mut delay = Duration::from_millis(if matches!(file.analysis, Analysis::Mermaid) {
            180
        } else if file.buffer.text().len_bytes() < 2 << 20 {
            12
        } else {
            100
        });
        if file.parse_due.replace(Instant::now() + delay).is_some() {
            return;
        }
        let path = path.to_owned();
        let executor = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            loop {
                executor.timer(delay).await;
                let next = this.update(cx, |app, _| {
                    let file = app.docs.get(&path)?;
                    if file.generation != generation {
                        return None;
                    }
                    let remaining = file.parse_due?.saturating_duration_since(Instant::now());
                    if !remaining.is_zero() {
                        return Some(remaining);
                    }
                    app.start_parse(&path);
                    None
                });
                let Ok(Some(remaining)) = next else { break };
                delay = remaining;
            }
        })
        .detach();
    }
    pub fn after_edit(&mut self, changes: Vec<Change>, cx: &mut Context<Self>) {
        self.finish_edit(changes, false, cx);
    }

    pub(super) fn finish_edit(
        &mut self,
        changes: Vec<Change>,
        typing: bool,
        cx: &mut Context<Self>,
    ) {
        if changes.is_empty() {
            return;
        }
        let path = self.pane().path.clone();
        let typing = typing && self.preview.as_ref() != Some(&path);
        if self.preview.as_ref() == Some(&path) {
            self.preview = None;
        }
        let f = self.docs.get_mut(&path).unwrap();
        let now = Instant::now();
        let generation = f.generation;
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
                p.view.anchor = translate(p.view.anchor, &changes);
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
        let timer = f.changed.is_none();
        f.changed.get_or_insert(now);
        f.last_input = Some(now);
        if needs_parse && self.data_mode() {
            // A field commit already represents a complete transaction. It
            // does not need the typing debounce, even for a multi-MiB table.
            self.start_parse(&path);
        } else if needs_parse {
            self.debounce_parse(&path, cx);
        }
        if timer {
            self.draft_timer(path, generation, cx);
        }
        self.message.clear();
        self.debounce_tex(cx);
        if typing && let Some(chrome) = &self.chrome {
            chrome.editor_changed(self.side == Side::Outline, cx);
        } else {
            cx.notify();
        }
    }
    fn draft_timer(&self, path: PathBuf, generation: u64, cx: &mut Context<Self>) {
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
                if d.saving && !ws::remote(&path)
                    || (start.elapsed() < Duration::from_secs(5)
                        && d.last_input.unwrap().elapsed() < Duration::from_millis(990))
                {
                    v.draft_timer(path, generation, cx);
                    return;
                }
                let draft = d.unsaved().then(|| (d.buffer.text().clone(), d.hash));
                if v.jobs.write(Write::Journal(path.clone(), draft)) {
                    d.changed = None
                } else {
                    v.draft_timer(path, generation, cx)
                }
            });
        })
        .detach();
    }
    pub fn save_file(&mut self, path: PathBuf, dest: PathBuf, force: Option<Digest>) {
        let save_as = path != dest;
        if save_as && (self.tabs.contains(&dest) || self.pending_save_as.contains(&dest)) {
            self.message = "File already open".into();
            return;
        }
        let Some(d) = self.docs.get_mut(&path) else {
            return;
        };
        if d.saving || d.readonly {
            return;
        }
        if self
            .tree_busy
            .as_ref()
            .is_some_and(|p| path.starts_with(p) || dest.starts_with(p))
        {
            self.message = "File operation in progress".into();
            return;
        }
        if d.unknown.is_some() && path == dest {
            let generation = d.generation;
            d.saving = self.jobs.files(true, true, move |fs, out| {
                let result = fs.fingerprint(&path).map_err(|e| e.to_string());
                let _ = out.send_blocking(Event::Verified(path, generation, result));
            });
            self.message = if d.saving {
                "Verifying last save…"
            } else {
                "File queue busy"
            }
            .into();
            return;
        }
        if d.conflict && force.is_none() && path == dest {
            self.confirm_conflict(path);
            return;
        }
        let expected = if path == dest {
            Some(force.unwrap_or(d.hash))
        } else {
            None
        };
        let pending_destination = dest.clone();
        let req = Write::Save {
            src: path,
            dest,
            generation: d.generation,
            serial: d.buffer.serial(),
            rope: d.buffer.text().clone(),
            bom: d.bom,
            expected,
        };
        if self.jobs.write(req) {
            d.saving = true;
            if save_as {
                self.pending_save_as.insert(pending_destination);
            }
            self.message = "Saving…".into()
        } else {
            self.message = "Save queue full; retry".into()
        }
    }
    pub fn submit_media(&mut self) {
        if self.cache.pending.is_empty() {
            return;
        }
        let mut diagrams = self
            .assets
            .iter()
            .filter(|a| matches!(a.media, violet_document::Media::Diagram(_)))
            .count();
        for asset in &self.cache.pending {
            let diagram = matches!(asset.media, violet_document::Media::Diagram(_));
            if self.assets.len() >= 8
                || (diagram && diagrams >= 2)
                || !self.assets.insert(asset.clone())
            {
                continue;
            }
            let key = asset.clone();
            let remote = ws::remote(&key.path);
            if !self.jobs.files(remote, !diagram, move |fs, s| {
                let start = Instant::now();
                let b = if remote {
                    fs.bytes(&key.path, &mut (32 << 20), &Cancel::default())
                        .and_then(|data| key.decode_bytes(&data))
                } else {
                    key.decode()
                }
                .map_err(|e| e.to_string());
                if diagram {
                    tracing::info!(
                        elapsed_us = start.elapsed().as_micros(),
                        ok = b.is_ok(),
                        "diagram rendered"
                    );
                }
                let _ = s.send_blocking(Event::Media(key, b));
            }) {
                self.assets.remove(asset);
            } else if diagram {
                diagrams += 1;
            }
        }
    }
    fn composing_in(&self, path: &Path) -> bool {
        self.ime.is_some()
            && self.palette.is_none()
            && self.panes.get(self.active).is_some_and(|p| p.path == path)
    }

    pub fn receive(&mut self, event: Event, w: &mut Window, cx: &mut Context<Self>) {
        // GPUI coalesces notifications within this update. A parse can be silent.
        if !matches!(
            event,
            Event::Parsed { .. } | Event::GitRoot(..) | Event::Git(..) | Event::Log(..)
        ) {
            cx.notify();
        }
        match event {
            Event::Settings(open, result) => self.settings_written(open, result, w),
            Event::Session(session) => self.resume_session(session),
            Event::Dropped(entries, skipped) => {
                if self.dialog.is_some()
                    || self.settings.row.is_some()
                    || self.ime.is_some()
                    || self.tree_busy.is_some()
                {
                    return;
                }
                for (path, dir) in entries {
                    if dir {
                        self.sidebar = true;
                        self.side = Side::Files;
                        self.history = None;
                        self.add_resolved_root(path);
                    } else {
                        self.open_resolved(path, None, false, false);
                    }
                }
                if skipped > 0 {
                    self.message = if self.chinese() {
                        format!("已跳过 {skipped} 个不可用或特殊项目")
                    } else {
                        format!("Skipped {skipped} unavailable or special items")
                    };
                }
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
            Event::Typeset(update) => self.typeset_result(update, w),
            Event::Log(path, generation, result) => self.log_result(path, generation, result, cx),
            Event::Page(path, generation, id, index, result) => {
                self.page_ready(path, generation, id, index, result)
            }
            Event::Tree(change, result) => self.finish_tree_action(change, result),
            Event::Refresh(path, generation, revision, result) => {
                // A preedit targets the current buffer but has not advanced its revision.
                let composing = self.composing_in(&path);
                if let Some(d) = self.docs.get_mut(&path)
                    && d.generation == generation
                {
                    if d.unsaved() || composing {
                        d.conflict = true;
                        self.message = "Changed on disk · local edits preserved".into();
                    } else if d.buffer.revision() == revision && !d.saving {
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
                        d.generation == g && d.buffer.revision() == rev && !d.saving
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
            Event::Loaded(request, result) => {
                let OpenRequest {
                    id,
                    key,
                    line,
                    split,
                    preview,
                    resume_view,
                    prepared,
                } = request;
                if let Some(view) = resume_view
                    && (view != self.view_serial
                        || id & !(1 << 63) != self.open_id
                        || !self.tabs.contains(&key)
                        || self.ime.is_some()
                        || self.dialog.is_some())
                {
                    return;
                }
                if preview && id != self.open_id {
                    return;
                }
                if id == 0
                    && !self
                        .docs
                        .get(&key)
                        .is_some_and(|d| !d.unsaved() && !d.saving)
                {
                    return;
                }
                let (f, draft) = match result {
                    Ok(pair) => pair,
                    Err(e) => {
                        self.message = format!("{}: {e}", filename(&key));
                        return;
                    }
                };
                let p = f.path.clone();
                if resume_view.is_some() && p != key {
                    self.message = "File location changed · reopen it from the file tree".into();
                    return;
                }
                if id != 0 && self.docs.contains_key(&p) {
                    self.switch(p, line, split, true);
                    return;
                }
                self.serial += 1;
                let mut d = FileDoc::new(f, self.serial, &self.config);
                if let Some((template, doc)) = prepared
                    && d.template() == Some(template)
                    && d.schema.is_none()
                    && doc.data.is_some()
                {
                    d.doc = doc;
                    d.parsed = 1;
                    d.parse = ParseState::Ready;
                }
                let mut recovered = false;
                if let Some((text, hash)) = draft
                    && text != *d.buffer.text()
                {
                    recovered = true;
                    d.conflict = hash != d.hash;
                    d.hash = hash;
                    d.lines = text.len_lines();
                    d.buffer = Buffer::new(text);
                    d.buffer.recovered();
                    // Detect the format from the restored content. It may
                    // be a complete conversation over a previously empty file.
                    d.analysis = Analysis::for_path(&p, &self.config);
                    d.schema = self
                        .config
                        .detect_trajectory(&mut d.analysis, &p, d.buffer.text());
                }
                if id == 0 {
                    for pane in &mut self.panes {
                        if pane.path == p {
                            for sel in &mut pane.sel {
                                sel.head = boundary(d.buffer.text(), sel.head);
                                sel.anchor = boundary(d.buffer.text(), sel.anchor);
                            }
                            pane.view.invalidate();
                            pane.highlight = None;
                        }
                    }
                }
                self.docs.insert(p.clone(), d);
                if id != 0 {
                    let old = self.preview.clone();
                    self.switch(p.clone(), line, split, id & (1 << 63) == 0);
                    if preview && !recovered {
                        self.preview = Some(p.clone());
                        if let Some(old) = old
                            && old != p
                            && !self.panes.iter().any(|v| v.path == old)
                        {
                            self.close(&old, false)
                        }
                    }
                    if image(&p) {
                        self.pane_mut().mode = Mode::Reading;
                    }
                    if recovered {
                        self.message = "Recovered draft · original unchanged".into();
                    }
                    if let Some(parent) = p.parent().filter(|p| p.is_absolute()) {
                        self.refresh_git(parent.into());
                    }
                    tracing::info!(
                        elapsed_ms = self.start.elapsed().as_millis(),
                        "buffer ready"
                    );
                }
            }
            Event::Dir(p, token, entries, done) => {
                if token.stopped() {
                    return;
                }
                if let Some(dir) = self.dirs.get_mut(&p) {
                    dir.children = entries;
                    dir.loading = !done;
                    self.tree.rebuild(&self.roots, &self.dirs)
                }
            }
            Event::Parsed {
                path,
                token,
                generation,
                revision,
                document,
                projection_unchanged,
            } => {
                let visible = self.panes.iter().any(|pane| pane.path == path);
                let spare = (!visible).then(|| self.spare_cache());
                if let Some(d) = self.docs.get_mut(&path)
                    && !token.stopped()
                    && d.generation == generation
                    && revision == d.buffer.revision()
                {
                    let weight = if let Some(free) = spare {
                        let cost = document.cache_weight(d.buffer.text().len_bytes()).max(1);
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
                    if !projection_unchanged {
                        d.parsed += 1;
                    }
                    d.pending = Default::default();
                    if visible && (!projection_unchanged || self.composing_in(&path)) {
                        cx.notify();
                    }
                }
            }
            Event::DiagramTile(id, key, result) => {
                if self.enlarged.as_ref().is_some_and(|view| view.id == id) {
                    self.diagram_tiles.ready(key, result, w, "Diagram");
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
                self.git_refresh.discovering.remove(&path);
                if root.as_ref() != Some(&path) && self.repos.remove(&path).is_some() {
                    self.sync_watch();
                    cx.notify();
                }
                if let Some(root) = root {
                    self.git_refresh.queued.insert(root);
                    self.schedule_git(cx);
                }
            }
            Event::Git(p, r) => {
                self.git_refresh.running.remove(&p);
                self.schedule_git(cx);
                let relevant = self
                    .roots
                    .iter()
                    .any(|root| p.starts_with(root) || root.starts_with(&p))
                    || self.docs.keys().any(|d| d.starts_with(&p));
                if relevant && self.repos.get(&p) != r.as_ref() {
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
            Event::Changed(paths) => {
                let first = self.pending_paths.is_empty();
                if paths.is_empty() {
                    self.pending_paths.insert(PathBuf::new());
                } else {
                    self.pending_paths.extend(paths.into_iter().filter(|p| {
                        !p.file_name()
                            .is_some_and(|f| f.to_string_lossy().starts_with(".tmp"))
                    }));
                }
                if first && !self.pending_paths.is_empty() {
                    let wait = cx.background_executor().timer(Duration::from_millis(80));
                    cx.spawn(async move |this, cx| {
                        wait.await;
                        let _ = this.update(cx, |v, cx| v.flush_watch(cx));
                    })
                    .detach();
                }
            }
            Event::External(p, g, actual) => {
                let composing = self.composing_in(&p);
                if let Some(d) = self.docs.get_mut(&p)
                    && !d.saving
                    && d.generation == g
                    && actual != Some(d.hash)
                {
                    if d.unsaved() || composing || actual.is_none() {
                        d.conflict = true;
                        self.message = if self.chinese() {
                            format!("{} 已在磁盘上更改", filename(&p))
                        } else {
                            format!("{} changed on disk", filename(&p))
                        };
                    } else {
                        self.load_file(p, None, false, false, None, 0)
                    }
                }
            }
            Event::Verified(path, g, result) => {
                let Some(d) = self.docs.get_mut(&path).filter(|d| d.generation == g) else {
                    return;
                };
                d.saving = false;
                let Some((sent, serial)) = d.unknown else {
                    return;
                };
                match result {
                    Ok(hash) if hash == sent => self.receive(
                        Event::Saved(path.clone(), path, g, serial, Ok(SaveOutcome::Saved(sent))),
                        w,
                        cx,
                    ),
                    Ok(hash) => {
                        d.unknown = None;
                        d.conflict = hash != d.hash;
                        self.close_after_save = None;
                        if d.conflict {
                            self.dialog = Some(Dialog::Conflict(path, Some(hash)))
                        } else {
                            self.message = "Previous save not applied; save again to retry".into()
                        }
                    }
                    Err(e) => {
                        self.close_after_save = None;
                        self.message = if self.chinese() {
                            format!("尚未核实保存结果：{e}")
                        } else {
                            format!("Save still unverified: {e}")
                        }
                    }
                }
            }
            Event::Saved(src, dest, g, serial, result) => {
                if src != dest {
                    self.pending_save_as.remove(&dest);
                }
                let Some(d) = self.docs.get_mut(&src) else {
                    return;
                };
                if d.generation != g {
                    return;
                }
                d.saving = false;
                match result {
                    Ok(SaveOutcome::Unknown(hash)) => {
                        d.unknown = Some((hash, serial));
                        self.jobs.write(Write::Journal(
                            src.clone(),
                            Some((d.buffer.text().clone(), d.hash)),
                        ));
                        self.close_after_save = None;
                        self.message = "Save unconfirmed · save again to verify".into();
                    }
                    Ok(SaveOutcome::Saved(hash)) => {
                        d.unknown = None;
                        d.hash = hash;
                        d.len = d.buffer.text().len_bytes() as u64;
                        d.buffer.mark_saved(serial);
                        if ws::remote(&dest) {
                            let draft = d.buffer.dirty().then(|| (d.buffer.text().clone(), hash));
                            self.jobs.write(Write::Journal(src.clone(), draft));
                        }
                        d.conflict = false;
                        self.message = "Saved".into();
                        if src != dest {
                            self.rebind(&src, &dest);
                            self.sync_watch();
                        }
                        let d = self.docs.get_mut(&dest).unwrap();
                        if d.buffer.dirty() {
                            d.changed = Some(Instant::now());
                            d.last_input = d.changed;
                            self.draft_timer(dest.clone(), g, cx);
                        } else {
                            d.changed = None;
                        }
                        if let Some(parent) = dest.parent() {
                            self.refresh_git(parent.into());
                        }
                        if self.close_after_save.as_ref() == Some(&src)
                            && !self.docs[&dest].buffer.dirty()
                        {
                            self.close_after_save = None;
                            self.close(&dest, false);
                        }
                    }
                    Err(e) => {
                        self.close_after_save = None;
                        if e == "File changed on disk" {
                            self.message = "Conflict · local changes preserved".into();
                            d.conflict = true;
                            self.confirm_conflict(src)
                        } else {
                            self.message = e;
                        }
                    }
                }
            }
            Event::Conflict(p, g, actual) => {
                if self
                    .docs
                    .get(&p)
                    .is_some_and(|d| d.generation == g && d.conflict)
                {
                    self.message = "Conflict · local changes preserved".into();
                    self.dialog = Some(Dialog::Conflict(p, actual))
                }
            }
            Event::Hits(id, items, done) => self.add_hits(id, items, done),
            Event::Message(s) => self.message = s,
        }
    }
}
