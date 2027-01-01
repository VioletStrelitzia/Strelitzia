use super::*;
use commands::Kind;
use gpui::ClipboardItem;
use ws::{Action, Mutation};

pub(super) struct Menu {
    pub path: PathBuf,
    pub dir: bool,
    pub position: Point<Pixels>,
    pub selected: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Item {
    Open,
    Split,
    NewFile,
    NewFolder,
    Search,
    Rename,
    Duplicate,
    Copy,
    Refresh,
    Remove,
    Pause,
    Resume,
    Delete,
}

impl Violet {
    pub(super) fn menu_items(&self, menu: &Menu) -> &'static [Item] {
        use Item::*;
        if self.roots.contains(&menu.path) {
            if self.navigation.paused.blocks(&menu.path) {
                &[Resume, Copy, Remove]
            } else if ws::remote(&menu.path) {
                &[NewFile, NewFolder, Search, Copy, Refresh, Remove]
            } else {
                &[NewFile, NewFolder, Search, Copy, Refresh, Pause, Remove]
            }
        } else if menu.dir {
            &[NewFile, NewFolder, Search, Rename, Copy, Refresh, Delete]
        } else {
            &[Open, Split, Rename, Duplicate, Copy, Delete]
        }
    }

    pub(super) fn choose_tree_item(&mut self, item: Item, cx: &mut Context<Self>) {
        let Some(Menu { path, dir, .. }) = self.tree_menu.take() else {
            return;
        };
        use Item::*;
        match item {
            Open | Split => self.open(path, None, item == Split, false),
            Duplicate => {
                self.palette(Kind::Entry(Action::CopyFile), cx);
                let name = duplicate_name(&path);
                let prompt = self.palette.as_mut().unwrap();
                prompt.edit(&name);
                prompt.select(Selection {
                    anchor: 0,
                    head: name.len(),
                });
                prompt.target = Some(path);
            }
            Copy => cx.write_to_clipboard(ClipboardItem::new_string(ws::display_path(&path))),
            Search => self.search_folder(path, cx),
            Refresh => self.read_dir(path),
            Pause => self.pause_folder(path),
            Resume => self.resume_folder(path, cx),
            Remove => {
                self.forget_pause(&path);
                self.navigation.removed_root = true;
                self.review.paths.invalidate();
                self.recent.retain(|p| !p.starts_with(&path));
                self.roots.retain(|root| root != &path);
                self.detach_remote(&path);
                if self
                    .tree_focus
                    .as_ref()
                    .is_some_and(|focused| focused.starts_with(&path))
                {
                    self.tree_focus = self.roots.first().cloned();
                }
                self.prune_tree(&path);
                self.tree.rebuild(&self.roots, &self.dirs);
                self.sync_watch();
            }
            Delete => self.open_dialog(Dialog::Delete(path, dir)),
            NewFile | NewFolder | Rename => {
                let action = match item {
                    NewFile => Action::NewFile,
                    NewFolder => Action::NewFolder,
                    _ => Action::Rename,
                };
                self.palette(Kind::Entry(action), cx);
                let prompt = self.palette.as_mut().unwrap();
                if item == Rename {
                    let name = filename(&path);
                    prompt.edit(&name);
                    let stem = path.file_stem().and_then(|s| s.to_str());
                    let end = if dir {
                        name.len()
                    } else {
                        stem.map_or(name.len(), str::len)
                    };
                    prompt.select(Selection {
                        anchor: 0,
                        head: end,
                    });
                }
                prompt.target = Some(path);
            }
        }
        cx.notify();
    }

    pub(super) fn start_tree_entry(&mut self, action: Action, cx: &mut Context<Self>) {
        let in_workspace = |path: &Path| self.roots.iter().any(|root| path.starts_with(root));
        let target = self
            .tree_focus
            .as_deref()
            .filter(|path| in_workspace(path))
            .map(Path::to_owned)
            .or_else(|| {
                self.panes
                    .get(self.active)
                    .and_then(|pane| pane.path.parent())
                    .filter(|path| in_workspace(path))
                    .map(Path::to_owned)
            })
            .or_else(|| self.roots.first().cloned());
        let Some(target) = target else {
            self.message = "Add a folder to the workspace first".into();
            cx.notify();
            return;
        };

        if self.prompt_resume(&target) {
            cx.notify();
            return;
        }
        self.docks.show(Side::Files);
        self.tree_focus = Some(target.clone());
        self.palette(Kind::Entry(action), cx);
        self.palette.as_mut().unwrap().target = Some(target);
        cx.notify();
    }

    pub(super) fn apply_tree_action(&mut self, action: Action, path: PathBuf, name: &str) {
        if self.prompt_resume(&path) {
            return;
        }
        let change = match Mutation::new(action, &path, name) {
            Ok(change) => change,
            Err(err) => {
                if let Some(p) = self.palette.as_mut() {
                    p.note = err.to_string()
                }
                return;
            }
        };
        self.dismiss();
        if self.tree_busy.is_some() {
            self.message = "Another file operation is in progress".into();
            return;
        }
        if self.roots.iter().any(|p| p.starts_with(&change.path))
            || self
                .docs
                .iter()
                .any(|(p, d)| p.starts_with(&change.path) && (d.save.is_some() || d.unsaved()))
            || change
                .destination
                .as_ref()
                .is_some_and(|to| self.tabs.iter().any(|p| p.starts_with(to)))
        {
            self.message = "Protected workspace or open changes".into();
            return;
        }
        let key = change.path.clone();
        self.tree_busy = self
            .jobs
            .files(ws::remote(&key), true, move |fs, s| {
                let result = fs.mutate(&change).map_err(|e| e.to_string());
                let _ = s.send_blocking(Event::Tree(change, result));
            })
            .then_some(key);
        self.message = if self.tree_busy.is_some() {
            "Updating…"
        } else {
            "File queue busy"
        }
        .into();
    }

    fn prune_tree(&mut self, path: &Path) {
        self.dirs.retain(|p, f| {
            let remove = p.starts_with(path)
                && !self
                    .roots
                    .iter()
                    .any(|root| root.starts_with(path) && p.starts_with(root));
            if remove {
                f.token.stop()
            }
            !remove
        });
        self.repos.retain(|p, _| !p.starts_with(path));
    }

    pub(super) fn finish_tree_action(&mut self, change: Mutation, result: Result<(), String>) {
        self.tree_busy = None;
        let path = change.path;
        if let Err(e) = result {
            self.message = format!("{}: {e}", filename(&path));
            return;
        }
        self.message.clear();
        if matches!(
            change.action,
            Action::Rename | Action::DeleteFile | Action::DeleteFolder
        ) {
            if self
                .tree_focus
                .as_ref()
                .is_some_and(|focused| focused.starts_with(&path))
            {
                let focused = self.tree_focus.take().unwrap();
                self.tree_focus = match change.destination.as_ref() {
                    Some(dest) => Some(
                        focused
                            .strip_prefix(&path)
                            .map_or_else(|_| dest.clone(), |suffix| dest.join(suffix)),
                    ),
                    None => path
                        .parent()
                        .map(Path::to_owned)
                        .or_else(|| self.roots.first().cloned()),
                };
            }
            self.recent.retain_mut(|p| {
                let Ok(suffix) = p.strip_prefix(&path) else {
                    return true;
                };
                let Some(dest) = &change.destination else {
                    return false;
                };
                *p = if suffix.as_os_str().is_empty() {
                    dest.clone()
                } else {
                    dest.join(suffix)
                };
                true
            });
            self.prune_tree(&path);
            let affected: Vec<_> = self
                .tabs
                .iter()
                .filter(|p| p.starts_with(&path))
                .cloned()
                .collect();
            for old in affected {
                if let Some(dest) = &change.destination {
                    let new = if old == path {
                        dest.clone()
                    } else {
                        dest.join(old.strip_prefix(&path).unwrap())
                    };
                    self.rebind(&old, &new);
                } else {
                    self.close(&old, false);
                }
            }
            self.sync_watch();
            self.tree.rebuild(&self.roots, &self.dirs);
        }
        let created = if change.action == Action::CopyFile {
            change.destination.clone()
        } else {
            (change.action == Action::NewFile).then(|| path.clone())
        };
        let refresh = change
            .destination
            .as_deref()
            .filter(|_| change.action == Action::CopyFile)
            .and_then(Path::parent)
            .or_else(|| path.parent());
        if let Some(parent) = refresh {
            self.read_dir(parent.to_owned())
        }
        if let Some(created) = created {
            if change.action == Action::NewFile {
                // A blank note is editable immediately. Empty grids and
                // diagrams need source text before their previews can exist.
                let place = initial_place(
                    created.clone(),
                    markdown(&created),
                    self.width,
                    &self.config,
                );
                self.places.insert(created.clone(), place);
            }
            self.tree_focus = created
                .parent()
                .map(Path::to_owned)
                .or_else(|| self.roots.first().cloned());
            self.open(created, None, false, false)
        }
    }

    pub(super) fn rebind(&mut self, old: &Path, new: &Path) {
        if self.tabs.iter().any(|p| p == new) {
            self.message = "Destination already open · original tab retained".into();
            return;
        }
        if self.navigation.pins.remove(old) {
            self.navigation.pins.insert(new.to_owned());
        }
        // Save As and rename change the path, not the contents. Keep an
        // existing table, tree or trajectory and the user's explicit schema
        // if its format did not change. In-flight parses are keyed by path.
        let same_format = extension(old) == extension(new) || (markdown(old) && markdown(new));
        let mut reparse = false;
        if let Some(mut d) = self.docs.remove(old) {
            d.suggestion = None;
            #[cfg(feature = "md-native")]
            {
                d.local_note = markdown(new) && !ws::remote(new) && d.pages.is_none();
                d.requested = None;
            }
            if let Some(pages) = &mut d.pages {
                pages.cancel_request();
            }
            if !same_format {
                d.analysis = Analysis::for_path(new, &self.config);
                d.schema = if d.pages.is_none() {
                    self.config
                        .detect_trajectory(&mut d.analysis, new, d.buffer.text())
                } else {
                    None
                };
                d.doc = Default::default();
                d.cache_weight = 0;
                d.parsed = 0;
                d.pending = Default::default();
            }
            reparse = !same_format || !matches!(d.parse, ParseState::Ready);
            self.docs.insert(new.to_owned(), d);
        }
        let remap = |place: &mut Place| {
            place.path = new.to_owned();
            if !same_format {
                place.mode = Mode::Source;
                place.x = 0.;
                place.offset = 0.;
            }
        };
        for log in self.docs.values_mut().filter_map(|d| d.log.as_mut()) {
            if log.source == old {
                log.source = new.to_owned()
            }
        }
        for pane in &mut self.panes {
            if pane.path == old {
                pane.path = new.to_owned();
                if !same_format {
                    pane.mode = Mode::Source;
                    pane.reader = None;
                    pane.view.x = 0.;
                    pane.view.offset = 0.;
                    pane.view.follow = true;
                }
                if !same_format || markdown(new) || image(new) {
                    pane.view.invalidate();
                }
            }
            for loc in pane.back.iter_mut().chain(&mut pane.forward) {
                if loc.path == old {
                    remap(loc)
                }
            }
        }
        if let Some(mut place) = self.places.remove(old) {
            remap(&mut place);
            self.places.insert(new.to_owned(), place);
        }
        for tab in &mut self.tabs {
            if tab == old {
                *tab = new.to_owned()
            }
        }
        if self.preview.as_deref() == Some(old) {
            self.preview = None
        }
        if !self.recent.iter().any(|p| p == new) {
            self.recent.truncate(63);
            self.recent.insert(0, new.to_owned());
        }
        self.release_remote_if_unused(old);
        if reparse {
            self.start_parse(new);
        }
    }
}

fn duplicate_name(path: &Path) -> String {
    let name = filename(path);
    match (
        path.file_stem().and_then(|s| s.to_str()),
        path.extension().and_then(|s| s.to_str()),
    ) {
        (Some(stem), Some(ext)) => format!("{stem} copy.{ext}"),
        _ => format!("{name} copy"),
    }
}
