#![cfg_attr(windows, windows_subsystem = "windows")]

mod code;
mod commands;
mod data;
mod diagram;
mod file_tree;
mod find;
#[cfg(target_os = "linux")]
mod graphics;
mod input;
mod jobs;
mod language;
mod log_view;
mod paging;
#[cfg(any(
    violet_startup_plan,
    all(test, target_os = "linux", target_arch = "x86_64")
))]
mod prime;
mod residency;
mod session;
mod settings;
mod tex;
mod tiles;
mod trajectory;
mod tree_actions;
mod ui;
#[cfg(windows)]
mod windows_host;
use commands::{Dialog, Palette};
use file_tree::{FileTree, Folder};
use gpui::{
    Bounds, Context, FocusHandle, Pixels, Point, UniformListScrollHandle, Window, WindowAppearance,
    WindowBounds, WindowOptions, prelude::*, px, size,
};
use jobs::{Event, Jobs};
use residency::ParseState;
use serde::Deserialize;
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};
use violet_core::{Buffer, Change, Rope, Selection, boundary, line_range, translate};
use violet_document::{Document, Mode};
use violet_editor::{Asset, Fonts, MediaCache, Theme, Typography, Viewport, Width};
use violet_workspace::{
    self as ws, Cancel, Digest, Entry, Hit, Repo, config_path, is_running_binary,
};

const NEW: &str = "\0violet-untitled-";
fn untitled(p: &Path) -> bool {
    p.to_string_lossy().starts_with(NEW)
}
fn filename(p: &Path) -> String {
    if untitled(p) {
        return format!(
            "Untitled {}",
            p.to_string_lossy()
                .trim_start_matches(NEW)
                .split('-')
                .next()
                .unwrap_or("")
        );
    }
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}
fn extension(p: &Path) -> String {
    if untitled(p) {
        "md".into()
    } else {
        let p = if p.is_absolute() {
            ws::archive_name(p).unwrap_or(p)
        } else {
            p
        };
        p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
    }
}
fn markdown(p: &Path) -> bool {
    matches!(extension(p).as_str(), "md" | "markdown" | "mdown")
}
fn image(p: &Path) -> bool {
    matches!(
        extension(p).as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg"
    )
}
fn root_dir() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
}

fn line_target(path: &Path) -> Option<(&Path, usize)> {
    let raw = path.to_str()?;
    let (file, n) = ws::split_line(raw);
    (file != raw).then_some((Path::new(file), n))
}

fn default_root() -> Option<PathBuf> {
    let dir = std::env::current_dir().ok()?;
    // A desktop launch from the installation folder is an empty workspace.
    let exe = std::env::current_exe().ok();
    (exe.as_deref().and_then(Path::parent) != Some(&dir)).then_some(dir)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Config {
    trajectories: trajectory::Registry,
    auto_pairs: Option<bool>,
    source_wrap: Option<bool>,
    formats: HashMap<String, data::Mount>,
    language: language::Language,
    cache_mib: Option<usize>,
    restore_session: bool,
    tex_engine: Option<String>,
    theme: Option<String>,
    fonts: Typography,
    keys: HashMap<String, String>,
    width: Option<String>,
}
impl Config {
    fn load() -> Self {
        match fs::read_to_string(config_path()) {
            Ok(s) => toml::from_str(&s).unwrap_or_else(|e| {
                tracing::warn!("{e}");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    fn theme(&self, appearance: WindowAppearance) -> Theme {
        Theme::load(match self.theme.as_deref() {
            Some("light") => false,
            Some("dark") => true,
            _ => matches!(
                appearance,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        })
    }
}

#[derive(Clone)]
enum Analysis {
    Plain,
    Markdown,
    Mermaid,
    Data(violet_document::data::Template),
    Code(String),
}
impl Analysis {
    fn for_path(path: &Path, config: &Config) -> Self {
        if markdown(path) || image(path) {
            return Self::Markdown;
        }
        let language = extension(path);
        if matches!(language.as_str(), "mmd" | "mermaid") {
            Self::Mermaid
        } else if let Some(template) = config.template(&language) {
            Self::Data(template)
        } else if violet_document::supported(&language) {
            Self::Code(language)
        } else {
            Self::Plain
        }
    }
}
const ANALYSIS_LIMIT: usize = 20 << 20;

struct FileDoc {
    schema: Option<Arc<violet_document::data::trajectory::Schema>>,
    pages: Option<Box<paging::Pages>>,
    log: Option<Box<log_view::Follow>>,
    pending_external_check: bool,
    buffer: Buffer,
    hash: Digest,
    readonly: bool,
    bom: bool,
    offset: u64,
    len: u64,
    conflict: bool,
    save: Option<Box<jobs::Save>>,
    unknown: Option<jobs::Unconfirmed>,
    doc: Arc<Document>,
    parsed: u64,
    pending: violet_document::Pending,
    lines: usize,
    analysis: Analysis,
    parse_due: Option<Instant>,
    parse: ParseState,
    cache_weight: usize,
    last_shown: u64,
    changed: Option<Instant>,
    last_input: Option<Instant>,
    generation: u64,
}
impl FileDoc {
    fn unsaved(&self) -> bool {
        self.unknown.is_some() || self.buffer.dirty()
    }
    fn new(f: ws::Loaded, generation: u64, config: &Config) -> Self {
        let mut analysis = Analysis::for_path(&f.path, config);
        let schema = if f.paged {
            None
        } else {
            config.detect_trajectory(&mut analysis, &f.path, &f.rope)
        };
        Self {
            schema,
            pages: f.paged.then(|| Box::new(paging::Pages::new(&f))),
            log: None,
            pending_external_check: false,
            analysis,
            parse_due: None,
            lines: f.rope.len_lines(),
            buffer: Buffer::new(f.rope),
            hash: f.hash,
            readonly: f.readonly,
            bom: f.bom,
            offset: f.offset,
            len: f.len,
            conflict: false,
            save: None,
            unknown: None,
            doc: Default::default(),
            parsed: 0,
            pending: Default::default(),
            parse: ParseState::Deferred,
            cache_weight: 0,
            last_shown: 0,
            changed: None,
            last_input: None,
            generation,
        }
    }
    fn rich(&self, path: &Path) -> bool {
        (matches!(self.analysis, Analysis::Mermaid | Analysis::Data(_)) || markdown(path))
            && self.can_parse()
    }
    fn can_parse(&self) -> bool {
        !matches!(self.analysis, Analysis::Plain)
            && self.buffer.text().len_bytes()
                <= if self.schema.is_some() {
                    ws::TRACE_LIMIT as usize
                } else {
                    ANALYSIS_LIMIT
                }
            && self.pages.is_none()
    }
}
#[derive(Clone, Debug)]
struct Place {
    path: PathBuf,
    sel: Vec<Selection>,
    mode: Mode,
    anchor: usize,
    offset: f32,
    x: f64,
    wrap: bool,
    width: Width,
}
impl Place {
    fn new(path: PathBuf, rich: bool, width: Width, config: &Config) -> Self {
        Self {
            wrap: config.source_wrap.unwrap_or(true),
            path,
            sel: vec![Selection::at(0)],
            mode: if rich { Mode::Live } else { Mode::Source },
            anchor: 0,
            offset: 0.,
            x: 0.,
            width,
        }
    }
    fn adjust(&mut self, c: &[Change]) {
        self.anchor = translate(self.anchor, c);
        for s in &mut self.sel {
            s.adjust(c)
        }
    }
}
struct Pane {
    reader: Option<Box<trajectory::Reader>>,
    path: PathBuf,
    sel: Vec<Selection>,
    mode: Mode,
    view: Viewport,
    back: Vec<Place>,
    forward: Vec<Place>,
    highlight: Option<Range<usize>>,
}
impl Pane {
    fn place(&self) -> Place {
        Place {
            path: self.path.clone(),
            sel: self.sel.clone(),
            mode: self.mode,
            anchor: self.view.anchor,
            offset: self.view.offset,
            x: self.view.x,
            wrap: self.view.wrap,
            width: self.view.width,
        }
    }
    fn from(place: Place, t: &Rope) -> Self {
        let mut view = Viewport::default();
        view.top = t.byte_to_line(place.anchor.min(t.len_bytes()));
        view.anchor = t.line_to_byte(view.top);
        view.width = place.width;
        view.offset = place.offset;
        view.x = place.x;
        view.wrap = place.wrap;
        let mut sel = place.sel;
        for s in &mut sel {
            s.head = boundary(t, s.head);
            s.anchor = boundary(t, s.anchor);
        }
        Self {
            reader: None,
            path: place.path,
            mode: place.mode,
            sel,
            view,
            back: vec![],
            forward: vec![],
            highlight: None,
        }
    }
    fn jump(&mut self, t: &Rope, line: usize) {
        let n = line.saturating_sub(1).min(t.len_lines() - 1);
        let pos = t.line_to_byte(n);
        self.sel = vec![Selection::at(pos)];
        self.view.jump(n);
        self.highlight = Some(line_range(t, n));
    }
    fn cursor(&self) -> usize {
        self.sel.last().unwrap().head
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Files,
    Git,
    History,
    Outline,
}
#[derive(Clone, Copy)]
enum Drag {
    Trace(usize),
    Message,
    TraceScroll(usize, violet_editor::ScrollDrag),
    MessageScroll(violet_editor::ScrollDrag),
    Sidebar,
    Select(usize),
    Divider,
    Tab(usize),
    Scrollbar(usize, violet_editor::ScrollDrag),
}
struct Preedit {
    rope: Rope,
    replace: Range<usize>,
    marked: Range<usize>,
    selection: Selection,
    painted: bool,
}
struct Violet {
    chrome: Option<Box<ui::Chrome>>,
    enlarged: Option<Box<ui::Enlarged>>,
    diagram_tiles: tiles::Tiles,
    tex: tex::State,
    close_after_save: Option<PathBuf>,
    focus: FocusHandle,
    config: Config,
    settings: settings::Panel,
    theme: Theme,
    fonts: AppFonts,
    width: Width,
    markdown_mode: session::MarkdownPreference,
    docs: HashMap<PathBuf, FileDoc>,
    tabs: Vec<PathBuf>,
    pending_save_as: HashSet<PathBuf>,
    recent: Vec<PathBuf>,
    preview: Option<PathBuf>,
    preview_load: Cancel,
    places: HashMap<PathBuf, Place>,
    panes: Vec<Pane>,
    active: usize,
    split: f32,
    sidebar: bool,
    side: Side,
    side_width: f32,
    zen: bool,
    roots: Vec<PathBuf>,
    tree: FileTree,
    tree_focus: Option<PathBuf>,
    tree_menu: Option<tree_actions::Menu>,
    tree_busy: Option<PathBuf>,
    dirs: HashMap<PathBuf, Folder>,
    repos: BTreeMap<PathBuf, Repo>,
    git_refresh: jobs::GitRefresh,
    history: Option<jobs::History>,
    jobs: Jobs,
    watcher: Option<ws::RecommendedWatcher>,
    watched: HashSet<PathBuf>,
    pending_paths: HashSet<PathBuf>,
    cache: MediaCache,
    view_serial: u64,
    assets: HashSet<Asset>,
    search: Cancel,
    search_id: u64,
    media_error: Option<String>,
    dialog: Option<Dialog>,
    palette: Option<Palette>,
    query_scroll: UniformListScrollHandle,
    drag: Option<Drag>,
    ime: Option<Preedit>,
    message: String,
    serial: u64,
    open_id: u64,
    first_paint: bool,
    first_render: bool,
    start: Instant,
    new_id: u64,
    find: find::DocumentSearch,
}

type AppFonts = Arc<LazyLock<Fonts, Box<dyn FnOnce() -> Fonts + Send + Sync>>>;

impl Violet {
    fn prepare_fonts(
        app: &gpui::Application,
        config: &Config,
        open: &[PathBuf],
        start: Instant,
    ) -> AppFonts {
        let settings = config.fonts.clone();
        let text = app.text_system();
        let document = open.first().map(|path| markdown(path));
        // First use and background discovery share a single result, even on a slow font store.
        let fonts: AppFonts = Arc::new(LazyLock::new(Box::new(move || {
            if let Err(err) = text.add_fonts(vec![
                Cow::Borrowed(lucide_icons::LUCIDE_FONT_BYTES),
                Cow::Borrowed(violet_editor::CHINESE_FACE),
                Cow::Borrowed(violet_editor::UI_FACE),
            ]) {
                tracing::warn!("Could not load bundled fonts: {err}");
            }
            Fonts::new(&settings, &text.all_font_names())
        })));
        let warm = fonts.clone();
        let text = app.text_system();
        app.background_executor()
            .spawn(async move {
                let mut visible = vec![warm.sans.clone(), gpui::font("lucide")];
                if let Some(markdown) = document {
                    visible.push(if markdown {
                        warm.serif.clone()
                    } else {
                        warm.mono.clone()
                    });
                }
                text.prewarm_fonts(&visible);
                tracing::info!(elapsed_ms = start.elapsed().as_millis(), "fonts ready");
            })
            .detach();
        fonts
    }

    fn prepare(
        roots: Vec<PathBuf>,
        open: Vec<PathBuf>,
        config: Config,
        fonts: AppFonts,
        launch: jobs::Launch,
        start: Instant,
        cx: &mut gpui::App,
    ) -> (Self, async_channel::Receiver<Event>) {
        let focus = cx.focus_handle();
        let theme = config.theme(cx.window_appearance());
        let width = match config.width.as_deref() {
            Some("focus") => Width::Focus,
            Some("full") => Width::Full,
            _ => Width::Fluid,
        };
        let jobs::Launch {
            jobs,
            events: rx,
            first,
        } = launch;
        let out = jobs.out.clone();
        let watcher = ws::watch(move |files| {
            let _ = out.try_send(Event::Changed(files));
        })
        .ok();
        let mut app = Self {
            chrome: None,
            enlarged: None,
            diagram_tiles: Default::default(),
            tex: Default::default(),
            close_after_save: None,
            focus,
            config,
            settings: Default::default(),
            theme,
            fonts,
            width,
            markdown_mode: Default::default(),
            docs: HashMap::new(),
            tabs: vec![],
            pending_save_as: HashSet::new(),
            recent: vec![],
            preview: None,
            preview_load: Cancel::default(),
            places: Default::default(),
            panes: vec![],
            active: 0,
            split: 0.5,
            sidebar: true,
            side: Side::Files,
            side_width: 260.,
            zen: false,
            roots: vec![],
            tree: FileTree::default(),
            tree_focus: None,
            tree_menu: None,
            tree_busy: None,
            dirs: Default::default(),
            repos: Default::default(),
            git_refresh: Default::default(),
            history: None,
            jobs,
            watcher,
            watched: Default::default(),
            pending_paths: Default::default(),
            cache: Default::default(),
            view_serial: 0,
            assets: Default::default(),
            search: Default::default(),
            search_id: 0,
            media_error: None,
            dialog: None,
            palette: None,
            query_scroll: Default::default(),
            drag: None,
            ime: None,
            message: String::new(),
            serial: u64::from(first.is_some()),
            open_id: u64::from(first.is_some()),
            first_paint: true,
            first_render: true,
            start,
            new_id: 0,
            find: Default::default(),
        };
        if roots.is_empty() && open.is_empty() {
            app.recover_drafts();
            if app.config.restore_session {
                return (app, rx);
            }
        }
        for path in roots {
            app.add_root(path);
        }
        if app.roots.is_empty()
            && let Some(root) = open
                .first()
                .and_then(|p| p.parent().map(Path::to_owned))
                .or_else(default_root)
        {
            app.add_root(root);
        }
        if let Some(first) = first {
            app.opening(&first);
        } else {
            for p in open {
                app.open(p, None, false, false)
            }
        }
        (app, rx)
    }

    fn attach(
        &mut self,
        rx: async_channel::Receiver<Event>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Register icon and CJK faces before any first-frame element can cache a fallback.
        LazyLock::force(&self.fonts);
        self.focus.focus(w, cx);
        w.set_window_title("Violet");
        self.theme = self.config.theme(w.appearance());
        cx.observe_window_appearance(w, |v, w, cx| {
            let theme = v.config.theme(w.appearance());
            if v.theme.dark != theme.dark {
                v.theme = theme;
                cx.notify();
            }
        })
        .detach();
        // Present files that finished during GPU setup without waiting for slow I/O.
        self.drain_ready(&rx, w, cx);
        let this = cx.weak_entity();
        w.on_window_should_close(cx, move |_, cx| {
            this.update(cx, |v, cx| v.may_quit(cx)).unwrap_or(true)
        });
        cx.spawn_in(w, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if cx
                    .update(|w, cx| {
                        this.update(cx, |v, cx| {
                            v.receive(event, w, cx);
                            v.drain_ready(&rx, w, cx);
                        })
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn drain_ready(
        &mut self,
        rx: &async_channel::Receiver<Event>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for _ in 0..15 {
            let Ok(event) = rx.try_recv() else { break };
            self.receive(event, w, cx);
        }
    }
    fn pane(&self) -> &Pane {
        &self.panes[self.active]
    }
    fn pane_mut(&mut self) -> &mut Pane {
        &mut self.panes[self.active]
    }
    fn current(&self) -> &FileDoc {
        &self.docs[&self.pane().path]
    }
    fn writable(&self) -> bool {
        !self.panes.is_empty()
            && self.enlarged.is_none()
            && !self.current().readonly
            && self.pane().mode != Mode::Reading
            && !self
                .tree_busy
                .as_ref()
                .is_some_and(|p| self.pane().path.starts_with(p))
    }
    fn switch(&mut self, p: PathBuf, line: Option<usize>, split: bool, record: bool) {
        if !self.docs.contains_key(&p) {
            if self.tabs.contains(&p) {
                self.open_resolved(p, line, split, false);
            }
            return;
        }
        self.show_loaded(p, line, split, record, None);
    }
    fn show_loaded(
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
        if !untitled(&p) && !log_view::is_log(&p) && self.recent.first() != Some(&p) {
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
    fn return_to(&mut self, forward: bool) {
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
        } else if !untitled(&path) && !log_view::is_log(&path) {
            self.places.insert(path.clone(), to);
            self.open_id += 1;
            self.load_file(path, None, false, false, self.open_id | (1 << 63));
        }
    }
    fn close(&mut self, path: &Path, discard: bool) {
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
        let index = self.tabs.iter().position(|p| p == path).unwrap_or(0);
        if discard {
            self.jobs.write(jobs::Write::Journal(path.into(), None));
        }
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
    }
    fn blank(&mut self) {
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
    fn may_quit(&mut self, cx: &mut Context<Self>) -> bool {
        if self.settings.pending > 0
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
fn main() {
    let start = Instant::now();
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|s| s == "--render-mermaid") {
        if diagram::render(&args[1..]).is_err() {
            std::process::exit(1);
        }
        return;
    }
    if args.iter().any(|s| s == "--font-license") {
        print!("{}", include_str!("../../../assets/fonts/OFL.txt"));
        return;
    }
    if args.iter().any(|s| s == "--help" || s == "-h") {
        println!(
            "Violet {}\nUsage: violet [DIRECTORY | FILE[:LINE] | ssh://[user@]host/path]…\n  --font-license  Show the embedded Chinese font license",
            env!("CARGO_PKG_VERSION")
        );
        return;
    }
    if args.iter().any(|s| s == "--version") {
        println!("Violet {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    #[cfg(violet_startup_plan)]
    prime::run();
    #[cfg(target_os = "linux")]
    graphics::prepare();
    tracing_subscriber::fmt()
        .with_max_level(if std::env::var_os("VIOLET_TRACE").is_some() {
            tracing::Level::INFO
        } else {
            tracing::Level::WARN
        })
        .init();
    let dir = root_dir();
    let (mut roots, mut open) = (Vec::new(), Vec::new());
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let mut parallel_input = false;
    for arg in args {
        if let Some(uri) = arg.to_str().filter(|s| s.starts_with("ssh://")) {
            match ws::remote_root(uri) {
                Ok(root) => roots.push(root),
                Err(err) => {
                    eprintln!("{err}");
                    std::process::exit(2)
                }
            }
        } else {
            let path = dir.join(arg);
            let meta = path.metadata().ok();
            if meta.as_ref().is_some_and(fs::Metadata::is_dir) {
                roots.push(path);
            } else {
                let target = if meta.is_none() {
                    line_target(&path).map_or(path.as_path(), |t| t.0)
                } else {
                    &path
                };
                let meta = meta.or_else(|| target.metadata().ok());
                if meta
                    .as_ref()
                    .is_some_and(|meta| is_running_binary(target, meta))
                {
                    continue;
                }
                #[cfg(all(target_os = "linux", target_env = "gnu"))]
                if !parallel_input
                    && meta.is_some_and(|m| ws::decoder_threads(m.len()) > 2)
                    && !image(&path)
                    && !tex::is_pdf(&path)
                    && ws::archive_name(&path).is_none()
                {
                    parallel_input = true;
                }
                open.push(path);
            }
        }
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    residency::prepare_allocator(parallel_input);
    let config = Config::load();
    let launch = jobs::Launch::begin(&config, &open);
    tracing::info!(
        elapsed_ms = start.elapsed().as_millis(),
        "creating platform"
    );
    let app = gpui_platform::application();
    tracing::info!(
        elapsed_ms = start.elapsed().as_millis(),
        "text system ready"
    );
    let fonts = Violet::prepare_fonts(&app, &config, &open, start);
    app.run(move |cx| {
        tracing::info!(elapsed_ms = start.elapsed().as_millis(), "platform ready");
        let (mut workbench, events) =
            Violet::prepare(roots, open, config, fonts, launch, start, cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let initial = size(px(1280.), px(840.));
        #[cfg(windows)]
        let initial = cx.primary_display().map_or(initial, |display| {
            let area = display.visible_bounds().size;
            size(
                initial.width.min(area.width * 0.94),
                initial.height.min(area.height * 0.93),
            )
        });
        let bounds = Bounds::centered(None, initial, cx);
        tracing::info!(elapsed_ms = start.elapsed().as_millis(), "opening window");
        let opening = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(520.), px(320.))),
                app_id: Some("violet".into()),
                #[cfg(windows)]
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Violet".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                window_decorations: Some(gpui::WindowDecorations::Client),
                ..Default::default()
            },
            move |w, cx| {
                tracing::info!(elapsed_ms = start.elapsed().as_millis(), "window ready");
                cx.new(|cx| {
                    workbench.attach(events, w, cx);
                    tracing::info!(
                        elapsed_ms = start.elapsed().as_millis(),
                        "workspace attached"
                    );
                    workbench
                })
            },
        );
        cx.spawn(async move |cx| {
            if let Err(err) = opening.await {
                tracing::error!("Could not open Violet: {err:#}");
                #[cfg(target_os = "linux")]
                graphics::retry();
                #[cfg(windows)]
                windows_host::startup_error(&format!("{err:#}"));
                cx.update(|cx| cx.quit());
            } else {
                tracing::info!(elapsed_ms = start.elapsed().as_millis(), "window drawn");
            }
        })
        .detach();
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn example_config() {
        let c: Config =
            toml::from_str(include_str!("../../../docs/settings.example.toml")).unwrap();
        let defaults = Typography::default();
        assert_eq!(c.fonts.body_size, defaults.body_size);
        assert_eq!(c.fonts.line_height, defaults.line_height);
        assert_eq!(c.source_wrap, Some(true));
        assert_eq!(c.keys["split"], "ctrl-\\");
    }
    #[test]
    fn navigation_preserves_place() {
        let t = Rope::from_str("one\ntwo\nthree\n");
        let config = Config::default();
        let mut pos = Place::new("doc.md".into(), true, Width::Focus, &config);
        pos.anchor = 4;
        pos.offset = 3.;
        pos.sel = vec![Selection { anchor: 4, head: 7 }];
        pos.adjust(&[Change {
            range: 0..0,
            inserted: 2,
        }]);
        let mut edited = t.clone();
        edited.insert(0, "x\n");
        let pane = Pane::from(pos, &edited);
        assert_eq!(pane.view.top, 2);
        assert_eq!(pane.view.offset, 3.);
        assert_eq!(pane.sel[0].range(), 6..9);
        assert_eq!(pane.mode, Mode::Live);
        assert!(pane.view.wrap);
    }

    #[test]
    fn source_wrap_is_a_per_pane_choice() {
        let text = Rope::from_str("中文正文 English");
        let default = Config::default();
        let off: Config = toml::from_str("source_wrap = false").unwrap();
        for name in [
            "note.md",
            "note.markdown",
            "a.JSON",
            "b.jsonc",
            "c.jsonl",
            "d.ndjson",
            "test.rs",
            "log.txt",
        ] {
            let place =
                |config| Place::new(name.into(), markdown(Path::new(name)), Width::Full, config);
            let mut pane = Pane::from(place(&default), &text);
            pane.mode = Mode::Source;
            assert!(pane.view.wrap);
            let split = Pane::from(pane.place(), &text);
            pane.view.toggle_wrap();
            assert!(!Pane::from(pane.place(), &text).view.wrap);
            assert!(split.view.wrap);
            assert!(!Pane::from(place(&off), &text).view.wrap);
        }
    }
}
