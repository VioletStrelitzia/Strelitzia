//! Only a user action can install a local file. Activating a reader reuses
//! the current buffer and never implicitly reconnects to an SSH host.
use super::*;
use violet_modules::runners::CATALOG;
use violet_modules::{Kind, Status};

#[derive(Default)]
pub struct Panel {
    pub busy: bool,
    pub note: String,
    // No per-frame filesystem probes while typing with the module list open.
    runners: std::cell::OnceCell<Box<[Status]>>,
}
impl Panel {
    pub fn runners(&self) -> &[Status] {
        self.runners.get_or_init(|| {
            CATALOG
                .iter()
                .map(|r| violet_modules::status(r.kind))
                .collect()
        })
    }
    pub fn refresh(&mut self) {
        self.runners.take();
    }
}

pub fn available(kind: Kind) -> bool {
    builtin(kind)
        || matches!(
            violet_modules::status(kind),
            Status::Installed | Status::Active | Status::Disabling | Status::Retiring
        )
}
fn builtin(kind: Kind) -> bool {
    cfg!(feature = "full") && kind.runner().is_none()
}
pub fn edition() -> &'static str {
    if cfg!(feature = "full") {
        "Full"
    } else {
        "Lite"
    }
}
pub fn label(kind: Kind) -> &'static str {
    if builtin(kind) {
        return "Built in";
    }
    match violet_modules::status(kind) {
        Status::Missing => "Not installed",
        Status::Installed => "Installed",
        Status::Disabled => "Disabled",
        Status::Disabling => "Disable on restart",
        Status::Retiring => "Remove on restart",
        Status::Active => "Active",
        Status::Unavailable => "Unavailable",
    }
}
pub enum Action {
    Install(PathBuf),
    Bundled,
    Remove,
    Enable(bool),
}
fn change(kind: Kind, action: Action) -> anyhow::Result<()> {
    anyhow::ensure!(!builtin(kind), "Built in");
    match action {
        Action::Install(file) => violet_modules::install(kind, &file),
        Action::Bundled => kind
            .runner()
            .ok_or_else(|| anyhow::anyhow!("Choose module"))?
            .install(),
        Action::Enable(enabled) => violet_modules::set_enabled(kind, enabled),
        Action::Remove => violet_modules::uninstall(kind),
    }
}
fn diagnostic(kind: Kind) -> &'static str {
    if !builtin(kind)
        && matches!(
            violet_modules::status(kind),
            Status::Installed | Status::Disabled
        )
        && violet_modules::verify_installed(kind).is_err()
    {
        return "Invalid";
    }
    label(kind)
}

pub fn configure(args: &[std::ffi::OsString]) -> bool {
    violet_modules::init(
        &ws::state_dir(),
        [
            option_env!("VIOLET_TRAJECTORY_HASH"),
            option_env!("VIOLET_SSH_HASH"),
        ],
    );
    let Some(cmd) = args.first().and_then(|a| a.to_str()) else {
        return false;
    };
    if cmd == "--modules" {
        println!(
            "Strelitzia {} {} · trajectory={} · ssh={}",
            env!("CARGO_PKG_VERSION"),
            edition(),
            diagnostic(Kind::Trajectory),
            diagnostic(Kind::Ssh)
        );
        for runner in CATALOG {
            println!("{}={}", runner.kind.name(), diagnostic(runner.kind));
        }
        return true;
    }
    let install = match cmd {
        "--install-module" => true,
        "--uninstall-module" | "--enable-module" | "--disable-module" => false,
        _ => return false,
    };
    let kind = match args.get(1).and_then(|v| v.to_str()) {
        Some("trajectory") => Kind::Trajectory,
        Some("ssh") => Kind::Ssh,
        id => CATALOG
            .iter()
            .find(|r| Some(r.kind.name()) == id)
            .map(|r| r.kind)
            .unwrap_or_else(|| {
                eprintln!("Unknown module. See --modules");
                std::process::exit(2)
            }),
    };
    let bundled = install && args.len() == 2 && kind.runner().is_some();
    if !bundled && args.len() != 2 + usize::from(install) {
        eprintln!("Invalid module arguments");
        std::process::exit(2)
    }
    let action = match cmd {
        "--enable-module" => Action::Enable(true),
        "--disable-module" => Action::Enable(false),
        "--uninstall-module" => Action::Remove,
        _ if bundled => Action::Bundled,
        _ => Action::Install(root_dir().join(&args[2])),
    };
    if let Err(e) = change(kind, action) {
        eprintln!("{e}");
        std::process::exit(1)
    }
    println!("{}: {}", kind.name(), label(kind));
    true
}

impl Violet {
    pub fn open_modules(&mut self) {
        self.dismiss();
        self.modules.refresh();
        self.docks.show(Side::Modules);
    }
    pub fn pick_module(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.modules.busy {
            return;
        }
        let result = cx.prompt_for_paths(gpui::PathPromptOptions {
            directories: false,
            files: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let file = result.await;
            let _ = this.update(cx, |v, cx| match file {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        v.change_module(kind, Action::Install(path), cx)
                    }
                }
                Ok(Ok(None)) if kind == Kind::Ssh && v.docks.side == Side::Remote => {
                    v.remote.note = "No file selected. You can install from a path.".into();
                    cx.notify()
                }
                Ok(Ok(None)) => {}
                _ => {
                    if kind == Kind::Ssh && v.docks.side == Side::Remote {
                        v.remote.note = "File picker unavailable. Install from a path.".into();
                    }
                    v.modules.note = "Could not open file picker".into();
                    cx.notify()
                }
            });
        })
        .detach();
    }
    pub fn change_module(&mut self, kind: Kind, action: Action, cx: &mut Context<Self>) {
        if self.modules.busy {
            return;
        }
        let install = matches!(
            action,
            Action::Install(_) | Action::Bundled | Action::Enable(true)
        );
        self.remote.resume_install =
            kind == Kind::Ssh && install && self.docks.side == Side::Remote && self.docks.open;
        self.open_modules();
        self.modules.note.clear();
        self.modules.busy = self.jobs.submit(true, move |out| {
            let result = change(kind, action).map_err(|e| e.to_string());
            let _ = out.send_blocking(Event::Module(kind, install, result));
        });
        if !self.modules.busy {
            self.modules.note = "File queue busy".into()
        }
        cx.notify()
    }
    pub fn module_ready(
        &mut self,
        kind: Kind,
        install: bool,
        result: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        self.modules.busy = false;
        self.modules.refresh();
        tracing::info!(
            name = kind.name(),
            install,
            ok = result.is_ok(),
            "module change"
        );
        let resume_ssh = std::mem::take(&mut self.remote.resume_install);
        if let Err(e) = result {
            self.modules.note = e;
            return;
        }
        self.modules.note = label(kind).into();
        if kind == Kind::Ssh
            && install
            && resume_ssh
            && self.docks.side == Side::Modules
            && self.palette.is_none()
            && self.dialog.is_none()
            && self.settings.row.is_none()
        {
            self.remote_form(None, ws::Auth::Auto, cx);
        }
        if !install || kind != Kind::Trajectory {
            return;
        }
        let mut visible = HashSet::new();
        for (path, doc) in &mut self.docs {
            if doc.schema.is_some() || doc.pages.is_some() || !doc.supports_traces() {
                continue;
            }
            let mut analysis = doc.analysis.clone();
            if let Some(s) = self
                .config
                .detect_trajectory(&mut analysis, path, doc.buffer.text())
            {
                doc.schema = Some(s);
                doc.analysis = analysis;
                doc.doc = Default::default();
                doc.pending = Default::default();
                doc.parsed = 0;
                doc.parse = ParseState::Deferred;
                doc.parse_due = None;
                doc.cache_weight = 0;
                visible.insert(path.clone());
            }
        }
        for (i, p) in self.panes.iter_mut().enumerate() {
            if visible.contains(&p.path) {
                p.view.invalidate();
                if i == self.active
                    && self.ime.is_none()
                    && self.palette.is_none()
                    && self.docs[&p.path]
                        .template()
                        .is_some_and(|t| t.open_as_data)
                {
                    p.mode = Mode::Live
                }
            }
        }
        self.parse_visible();
        cx.notify()
    }
}
