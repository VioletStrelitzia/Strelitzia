//! Explicit local imports. Looking at a package does not load or install it.
//! Even a valid ZIP supplies no executable commands or destination paths.
use super::*;
use anyhow::{Context as _, Result, ensure};
use violet_document::archive::Archive;
use violet_modules::runners::Runner;

pub(crate) enum Package {
    Single(Kind, PathBuf),
    Languages,
}

pub(crate) fn package_path(path: &Path) -> bool {
    if !path.is_absolute() || ws::remote(path) {
        return false;
    }
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    name.rsplit_once('.').is_some_and(|(stem, ext)| {
        ext.eq_ignore_ascii_case("vmod")
            || (ext.eq_ignore_ascii_case("zip")
                && stem
                    .rsplit('-')
                    .next()
                    .is_some_and(|n| n.eq_ignore_ascii_case("runners")))
    })
}

pub(crate) fn inspect(path: PathBuf) -> Result<Package> {
    ensure!(package_path(&path), "Choose a local .vmod or runners.zip");
    if extension(&path) == "vmod" {
        return Ok(Package::Single(violet_modules::identify(&path)?, path));
    }
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= 256 << 10,
        "Invalid language bundle"
    );
    let zip = Archive::open(fs::File::open(path)?).context("Invalid language bundle")?;
    // Unique, normalized member names, no ZIP extraction and no discovery.
    ensure!(
        zip.names().count() == CATALOG.len() + 1 && zip.index("runners/LICENSE.txt").is_some(),
        "Invalid language bundle"
    );
    for r in CATALOG {
        let name = format!("runners/{}.vmod", r.kind.name());
        let i = zip.index(&name).context("Invalid language bundle")?;
        ensure!(
            r.matches(&zip.read(i, 4096).context("Invalid language bundle")?),
            "Invalid language bundle"
        );
    }
    Ok(Package::Languages)
}

pub(crate) fn tool(runner: &Runner) -> Option<PathBuf> {
    runner
        .recipe()
        .ok()?
        .candidates()
        .iter()
        .find_map(|n| ws::utility::executable(n).ok())
}

pub(crate) struct Entry {
    pub state: Status,
    pub tool: Option<PathBuf>,
}
pub(crate) struct Inventory {
    pub id: u64,
    pub entries: Box<[Entry]>,
    pub native: [Status; 2],
}

impl Violet {
    pub(crate) fn scan_tools(&mut self) {
        self.modules.request += 1;
        let id = self.modules.request;
        if !self.jobs.submit(false, move |out| {
            let entries = CATALOG
                .iter()
                .map(|r| Entry {
                    state: violet_modules::status(r.kind),
                    tool: tool(r),
                })
                .collect();
            let native = [Kind::Trajectory, Kind::Ssh].map(violet_modules::status);
            let _ = out.send_blocking(Event::Tools(Inventory {
                id,
                entries,
                native,
            }));
        }) {
            self.modules.note = "File queue busy".into();
        }
    }

    pub(crate) fn pick_package(&mut self, cx: &mut Context<Self>) {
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
            let _ = this.update(cx, |v, cx| {
                match file {
                    Ok(Ok(Some(paths))) => {
                        if let Some(file) = paths.into_iter().next() {
                            if package_path(&file) {
                                v.open(file, None, false, false);
                            } else {
                                v.modules.note = "Choose a local .vmod or runners.zip".into();
                            }
                        }
                    }
                    Ok(Ok(None)) => (),
                    _ => v.modules.note = "Could not open file picker".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn offer_package(&mut self, id: u64, result: Result<Package, String>) {
        if let Some(next) = self.bulk.pop_front() {
            self.open(next, None, false, false);
        }
        if id != self.open_id
            || self.dialog.is_some()
            || self.ime.is_some()
            || self.palette.is_some()
            || self.settings.row.is_some()
            || self.modules.busy
        {
            return;
        }
        self.message.clear();
        self.open_modules();
        match result {
            Ok(p) => self.modules.package = Some(p),
            Err(e) => self.modules.note = e,
        }
    }

    pub(crate) fn accept_package(&mut self, cx: &mut Context<Self>) {
        if self.modules.busy {
            return;
        }
        match self.modules.package.take() {
            Some(Package::Single(kind, path)) => {
                self.change_module(kind, Action::Install(path), cx)
            }
            Some(Package::Languages) => {
                // Use the identical bundled data. Preserve intentionally disabled modules.
                self.modules.busy = self.jobs.submit(true, move |out| {
                    let result = CATALOG
                        .iter()
                        .filter(|r| violet_modules::status(r.kind) == Status::Missing)
                        .try_for_each(Runner::install)
                        .map_err(|e| e.to_string());
                    let _ = out.send_blocking(Event::Bundle(result));
                });
                if !self.modules.busy {
                    self.modules.note = "File queue busy".into()
                }
            }
            None => (),
        }
        cx.notify();
    }
}

#[test]
fn explicit_local_packages_only() {
    let base = std::env::current_dir().unwrap();
    assert!(package_path(&base.join("Python.VMOD")));
    assert!(package_path(&base.join("Strelitzia-0.2.6-runners.zip")));
    assert!(!package_path(&base.join("data.zip")));
    assert!(!package_path(Path::new("script.vmod")));
    let temp = tempfile::tempdir().unwrap();
    let invalid = temp.path().join("runners.zip");
    fs::write(&invalid, b"Not an archive").unwrap();
    assert!(inspect(invalid).is_err());
}
