// hygiene: allow-long(reason="Window state and application startup share this root. Jobs, commands and session logic have dedicated modules.")
#![cfg_attr(windows, windows_subsystem = "windows")]

mod code;
mod commands;
mod compare;
mod data;
mod diagram;
mod examples;
mod file_tree;
mod find;
mod format;
#[cfg(target_os = "linux")]
mod graphics;
mod icons;
mod input;
mod jobs;
mod language;
mod log_view;
mod modules;
mod navigation;
mod paging;
#[cfg(any(
    violet_startup_plan,
    all(test, target_os = "linux", target_arch = "x86_64")
))]
mod prime;
mod reading;
mod remote;
mod residency;
mod review;
mod run;
mod session;
mod settings;
mod sheets;
mod tabs;
mod tex;
mod tiles;
mod trajectory;
mod tree_actions;
mod ui;
#[cfg(windows)]
mod windows_host;
mod workbench;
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
use tabs::OpenAt;
use violet_core::{Buffer, Change, Rope, Selection, boundary, line_range};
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
        p.extension()
            .and_then(|s| s.to_str())
            .unwrap_or("md")
            .to_ascii_lowercase()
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
const MARKDOWN_ENGINE: &str = if cfg!(feature = "md-native") {
    "native"
} else {
    "reference"
};
const DEVELOPMENT: bool = cfg!(any(feature = "md-native", feature = "md-trial"));
const APP_VERSION: &str = if DEVELOPMENT {
    "0.3-dev"
} else {
    env!("CARGO_PKG_VERSION")
};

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
    libraries: violet_workbench::citation::Libraries,
    trajectories: trajectory::Registry,
    language_servers: HashMap<String, navigation::Server>,
    auto_pairs: Option<bool>,
    source_wrap: Option<bool>,
    formats: HashMap<String, data::Mount>,
    language: language::Language,
    cache_mib: Option<usize>,
    restore_session: bool,
    pdf_continuous: Option<bool>,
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
    reading: Option<Box<reading::Reading>>,
    workbook: Option<Box<sheets::Mount>>,
    suggestion: Option<&'static str>,
    comparison: Option<Box<compare::Comparison>>,
    schema: Option<Arc<violet_document::data::trajectory::Schema>>,
    pages: Option<Box<paging::Pages>>,
    #[cfg(feature = "md-native")]
    local_note: bool,
    #[cfg(feature = "md-native")]
    requested: Option<Box<[Range<usize>]>>,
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
    cool: Option<ws::Cancel>,
    latest: jobs::Latest,
    parse: ParseState,
    cache_weight: usize,
    rebuild_us: u64,
    visits: u32,
    last_shown: u64,
    changed: Option<Instant>,
    drafted: bool,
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
            reading: None,
            workbook: None,
            schema,
            comparison: None,
            suggestion: None,
            pages: f.paged.then(|| Box::new(paging::Pages::new(&f))),
            #[cfg(feature = "md-native")]
            local_note: markdown(&f.path) && !ws::remote(&f.path) && !f.paged,
            #[cfg(feature = "md-native")]
            requested: None,
            log: None,
            pending_external_check: false,
            analysis,
            parse_due: None,
            cool: None,
            latest: Default::default(),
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
            rebuild_us: 0,
            visits: 0,
            last_shown: 0,
            changed: None,
            drafted: false,
            last_input: None,
            generation,
        }
    }
    fn rich(&self, path: &Path) -> bool {
        (matches!(self.analysis, Analysis::Mermaid | Analysis::Data(_)) || markdown(path))
            && self.can_parse()
    }
    #[cfg(feature = "md-native")]
    fn windowed(&self) -> bool {
        self.allows_window(self.buffer.text().len_bytes())
    }
    #[cfg(feature = "md-native")]
    fn allows_window(&self, bytes: usize) -> bool {
        self.local_note
            && self.pages.is_none()
            && matches!(self.analysis, Analysis::Markdown)
            && violet_document::window_limit(bytes)
            && bytes <= ws::EDIT_LIMIT as usize
    }
    fn can_parse(&self) -> bool {
        #[cfg(feature = "md-native")]
        if self.windowed() {
            return true;
        }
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
type Place = violet_workbench::ViewState<Mode, Width>;
fn initial_place(path: PathBuf, rich: bool, width: Width, config: &Config) -> Place {
    Place::new(
        path,
        if rich { Mode::Live } else { Mode::Source },
        width,
        config.source_wrap.unwrap_or(true),
    )
}
struct Pane {
    id: violet_workbench::ViewId,
    probes: Vec<(&'static str, Instant)>,
    chapter: Option<usize>,
    reader: Option<Box<trajectory::Reader>>,
    cell_anchor: Option<violet_document::data::Cell>,
    path: PathBuf,
    sel: Vec<Selection>,
    mode: Mode,
    view: Viewport,
    back: Vec<Place>,
    forward: Vec<Place>,
    highlight: Option<Range<usize>>,
}
impl Pane {
    fn probe_start() -> Option<Instant> {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        ENABLED
            .get_or_init(|| std::env::var_os("VIOLET_WORK_EVENTS").is_some())
            .then(Instant::now)
    }
    fn probe(&mut self, kind: &'static str) {
        if self.probes.len() < 512
            && let Some(t) = Self::probe_start()
        {
            self.probes.push((kind, t));
        }
    }
    fn place(&self) -> Place {
        Place {
            chapter: self.chapter,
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
            id: violet_workbench::ViewId::new(),
            probes: Vec::new(),
            chapter: place.chapter,
            reader: None,
            cell_anchor: None,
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
use violet_workbench::layout::Side;
#[derive(Clone, Copy)]
enum Drag {
    Illustration(usize),
    Grid(usize),
    Field(usize),
    Pdf,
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
    modules: modules::Panel,
    console: Option<Box<run::Console>>,
    remote: Box<remote::Remote>,
    theme: Theme,
    fonts: AppFonts,
    width: Width,
    markdown_mode: session::MarkdownPreference,
    docs: HashMap<PathBuf, FileDoc>,
    tabs: Vec<PathBuf>,
    navigation: Box<session::Navigation>,
    reclaim_after_close: bool,
    pending_save_as: HashSet<PathBuf>,
    recent: Vec<PathBuf>,
    preview: Option<PathBuf>,
    first_trace: Option<(PathBuf, Vec<String>)>,
    preview_load: Cancel,
    places: HashMap<PathBuf, Place>,
    panes: Vec<Pane>,
    active: usize,
    split: f32,
    docks: workbench::Docks,
    zen: bool,
    roots: Vec<PathBuf>,
    tree: FileTree,
    tree_focus: Option<PathBuf>,
    popup: Option<ui::Popup>,
    tree_menu: Option<tree_actions::Menu>,
    tree_busy: Option<PathBuf>,
    dirs: HashMap<PathBuf, Folder>,
    repos: BTreeMap<PathBuf, Repo>,
    git_refresh: jobs::GitRefresh,
    history: Option<jobs::History>,
    jobs: Jobs,
    watcher: Option<ws::RecommendedWatcher>,
    watched: HashSet<PathBuf>,
    cache: MediaCache,
    view_serial: u64,
    assets: HashSet<Asset>,
    search: Cancel,
    search_id: u64,
    media_error: Option<String>,
    dialog: Option<Dialog>,
    dialog_index: usize,
    save_all: Option<commands::SaveAll>,
    palette: Option<Palette>,
    query_scroll: UniformListScrollHandle,
    drag: Option<Drag>,
    ime: Option<Preedit>,
    message: String,
    serial: u64,
    bulk: std::collections::VecDeque<PathBuf>,
    open_id: u64,
    inspection_id: u64,
    first_paint: bool,
    first_render: bool,
    start: Instant,
    new_id: u64,
    find: find::DocumentSearch,
    review: Box<review::Review>,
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
                Cow::Borrowed(icons::FONT),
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
                let mut visible = vec![warm.sans.clone(), gpui::font(icons::FAMILY)];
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
        let watcher = jobs.watch();
        let mut app = Self {
            chrome: None,
            enlarged: None,
            diagram_tiles: Default::default(),
            tex: Default::default(),
            close_after_save: None,
            focus,
            config,
            settings: Default::default(),
            remote: Default::default(),
            modules: Default::default(),
            console: None,
            theme,
            fonts,
            width,
            markdown_mode: Default::default(),
            docs: HashMap::new(),
            tabs: vec![],
            navigation: Default::default(),
            reclaim_after_close: false,
            pending_save_as: HashSet::new(),
            recent: vec![],
            preview: None,
            first_trace: None,
            preview_load: Cancel::default(),
            places: Default::default(),
            panes: vec![],
            active: 0,
            split: 0.5,
            docks: workbench::Docks::default(),
            zen: false,
            roots: vec![],
            tree: FileTree::default(),
            tree_focus: None,
            popup: None,
            tree_menu: None,
            tree_busy: None,
            dirs: Default::default(),
            repos: Default::default(),
            git_refresh: Default::default(),
            history: None,
            jobs,
            watcher,
            watched: Default::default(),
            cache: Default::default(),
            view_serial: 0,
            assets: Default::default(),
            search: Default::default(),
            search_id: 0,
            media_error: None,
            dialog: None,
            dialog_index: 0,
            save_all: None,
            palette: None,
            query_scroll: Default::default(),
            drag: None,
            ime: None,
            message: String::new(),
            serial: u64::from(first.is_some()),
            inspection_id: 0,
            bulk: Default::default(),
            open_id: u64::from(first.is_some()),
            first_paint: true,
            first_render: true,
            start,
            new_id: 0,
            find: Default::default(),
            review: Default::default(),
        };
        app.navigation.load_recent();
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
        if app.roots.is_empty() && open.is_empty() {
            app.docks.open = false;
        }
        if let Some(first) = first {
            app.opening(&first);
        } else {
            // Avoid filling the bounded file queue or retaining a hundred
            // decoded documents on the event channel before the first frame.
            let mut paths = open.into_iter();
            for p in paths.by_ref().take(12) {
                app.open(p, None, false, false)
            }
            app.bulk = paths.collect();
        }
        (app, rx)
    }

    fn attach(
        &mut self,
        rx: async_channel::Receiver<Event>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(windows)]
        windows_host::set_formula_rendering();
        // Register icon and CJK faces before any first-frame element can cache a fallback.
        LazyLock::force(&self.fonts);
        self.focus.focus(w, cx);
        w.set_window_title("Strelitzia");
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
}
fn main() {
    if let Some(ok) = remote::askpass::helper() {
        std::process::exit(if ok { 0 } else { 1 })
    }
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
            "Strelitzia {} {}\nUsage: violet [DIRECTORY | FILE[:LINE] | ssh://[user@]host[:port]/path]…\n  --markdown-engine  Show Markdown engine\n  --profile-name     Show storage profile\n  --font-license  Show the embedded Chinese font license\n  --modules       Check installed offline modules",
            APP_VERSION,
            modules::edition()
        );
        #[cfg(not(feature = "full"))]
        println!(
            "  --install-module (trajectory|ssh) FILE.vmod\n  --enable-module (trajectory|ssh)\n  --disable-module (trajectory|ssh)\n  --uninstall-module (trajectory|ssh)"
        );
        println!(
            "  --install-module LANGUAGE [FILE.vmod]\n  --enable-module LANGUAGE | --disable-module LANGUAGE | --uninstall-module LANGUAGE"
        );
        return;
    }
    let engine = MARKDOWN_ENGINE;
    if args.iter().any(|s| s == "--markdown-engine") {
        println!("{engine}");
        return;
    }
    if args.iter().any(|s| s == "--profile-name") {
        println!("{}", ws::profile_dir());
        return;
    }
    if args.iter().any(|s| s == "--version") {
        if DEVELOPMENT {
            println!(
                "Strelitzia {APP_VERSION} (Markdown {engine}) {}",
                modules::edition()
            );
            return;
        }
        println!("Strelitzia {} {}", APP_VERSION, modules::edition());
        return;
    }
    if modules::configure(&args) {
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
                app_id: Some(ws::profile_dir().into()),
                #[cfg(windows)]
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("Strelitzia".into()),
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
                tracing::error!("Could not open Strelitzia: {err:#}");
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
        let mut pos = initial_place("doc.md".into(), true, Width::Focus, &config);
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
                |config| initial_place(name.into(), markdown(Path::new(name)), Width::Full, config);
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
