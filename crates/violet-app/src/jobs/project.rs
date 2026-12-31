//! Directory reads, file watches and coalesced repository refreshes.
use super::*;
impl Violet {
    pub fn add_root(&mut self, p: PathBuf) {
        if self.prompt_resume(&p) {
            return;
        }
        let p = if ws::remote(&p) {
            p
        } else {
            ws::canonicalize(&p).unwrap_or(p)
        };
        self.add_resolved_root(p);
    }
    pub(crate) fn add_resolved_root(&mut self, p: PathBuf) {
        if self.prompt_resume(&p) {
            return;
        }
        if ws::remote(&p) && !modules::available(violet_modules::Kind::Ssh) {
            self.open_modules();
            return;
        }
        if self.roots.contains(&p) {
            return;
        }
        if self.tree_focus.is_none() {
            self.tree_focus = Some(p.clone());
        }
        if let Some(host) = ws::host(&p) {
            self.remote.detached.remove(host);
        }
        self.navigation.track(&p);
        self.roots.push(p.clone());
        self.read_dir(p);
    }
    pub fn read_dir(&mut self, p: PathBuf) {
        self.list_folder(p, true);
    }
    fn list_folder(&mut self, p: PathBuf, indicate: bool) -> bool {
        if self.navigation.paused.blocks(&p) {
            return false;
        }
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
            }) && !worker.stopped()
            {
                let _ = s.send_blocking(Event::Message(format!("{}: {e}", filename(&path))));
            }
            if worker.stopped() {
                return;
            }
            all.sort_unstable_by(by_name);
            let _ = s.send_blocking(Event::Dir(path, worker, all, true));
        }) {
            self.message = "Folder queue busy".into();
            return false;
        }
        if let Some(folder) = self.dirs.get_mut(&p) {
            folder.token.stop();
            folder.token = token;
            // A background rescan keeps the old list visible. A newly
            // expanded folder still needs its loading indicator cleared.
            folder.loading |= indicate;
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
        self.discover_git(p, refresh);
        true
    }
    pub fn toggle_dir(&mut self, p: PathBuf) {
        if self.prompt_resume(&p) {
            return;
        }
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
        if self.jobs.files(remote, false, move |fs, out| {
            let result = fs
                .git_transport(&path)
                .and_then(|cmd| ws::history(&path, cmd, start))
                .map_err(|e| e.to_string());
            let _ = out.send_blocking(Event::History(request, result));
        }) {
            self.docks.side = Side::History;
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
        self.discover_git(path, true);
    }
    pub(super) fn discover_git(&mut self, path: PathBuf, force: bool) {
        if self.navigation.paused.blocks(&path) {
            return;
        }
        let remote = ws::remote(&path);
        if remote && self.docks.side != Side::Git {
            return;
        }
        if let Some(existing) = self.git_refresh.discovering.get_mut(&path) {
            *existing |= force;
            return;
        }
        self.git_refresh.discovering.insert(path.clone(), force);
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
    pub(super) fn schedule_git(&mut self, cx: &mut Context<Self>) {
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
            if self.navigation.paused.intersects(&root) {
                continue;
            }
            let remote = ws::remote(&root);
            if remote && self.docks.side != Side::Git {
                continue;
            }
            // A change during a status command needs exactly one follow-up query.
            if self.git_refresh.running.contains_key(&root) {
                self.git_refresh.queued.insert(root);
                continue;
            }
            let path = root.clone();
            let token = Cancel::default();
            self.git_refresh.running.insert(root.clone(), token.clone());
            if !self.jobs.files(remote, false, move |fs, s| {
                if token.stopped() {
                    return;
                }
                let result = fs
                    .git_transport(&path)
                    .and_then(|cmd| ws::git_status_in_background(&path, cmd, &token))
                    .ok();
                if !token.stopped() {
                    let _ = s.send_blocking(Event::Git(path, token, result));
                }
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
    pub(crate) fn check_external(&mut self, path: &Path) {
        let Some(doc) = self.docs.get_mut(path) else {
            return;
        };
        // A notification between rename and directory sync can be our own
        // write, an external edit, or both. Compare once the final save has
        // supplied the correct base hash, even if this tab remains visible.
        if doc.save.is_some() {
            doc.pending_external_check = true;
            return;
        }
        let generation = doc.generation;
        let base = doc.hash;
        let p = path.to_owned();
        doc.pending_external_check = !self.jobs.files(ws::remote(&p), true, move |fs, s| {
            let hash = fs.fingerprint(&p).ok();
            let _ = s.send_blocking(Event::External(p, generation, base, hash));
        });
    }
    pub(super) fn flush_watch(&mut self, paths: HashSet<PathBuf>, cx: &mut Context<Self>) {
        let all = paths.contains(Path::new(""));
        self.tex.changed_files(&paths, all);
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
            if !self.list_folder(p, false) {
                cx.notify();
            }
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
                cx.notify();
                self.message = if chinese {
                    format!("{} 已更改，请重新加载", filename(p))
                } else {
                    format!("{} changed · reload to continue", filename(p))
                };
            }
            if !untitled(p)
                && !compare::virtual_file(p)
                && d.reading.is_none()
                && d.workbook.is_none()
                && d.log.is_none()
                && d.unknown.is_none()
                && d.pages.is_none()
                && (all || paths.contains(p))
            {
                if !all
                    && !d.unsaved()
                    && following.contains(p)
                    && !self.panes.iter().any(|pane| pane.path == *p)
                {
                    d.pending_external_check = true;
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
}
