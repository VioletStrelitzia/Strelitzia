//! A paused local root remains in the tree. It has no directory jobs, search
//! scope or Git status worker. Existing documents retain their undo stacks,
//! save checks and parent watches. Pausing is not a filesystem permission.
use super::*;

impl Violet {
    /// Point at the lock without probing the path, even on an offline mount.
    pub(crate) fn prompt_resume(&mut self, path: &Path) -> bool {
        let Some(root) = self.navigation.paused.ancestor(path) else {
            return false;
        };
        self.docks.show(Side::Files);
        self.tree_focus = Some(root.clone());
        self.docks.reveal = None;
        if let Some(index) = self.tree.root_row(root) {
            self.docks
                .tree_scroll
                .scroll_to_item(index, gpui::ScrollStrategy::Center);
        }
        self.message = if self.chinese() {
            format!("「{}」已暂停，请在文件栏点击「恢复」", filename(root))
        } else {
            format!("{} is paused. Select Resume in Files.", filename(root))
        };
        true
    }

    fn clear_scope(&mut self) {
        self.dismiss();
        self.review.clear();
        self.review.hits.shrink_to_fit();
        self.review.names.shrink_to_fit();
        self.review.rows.shrink_to_fit();
        self.review.folder = None;
        self.review.paths.invalidate();
        self.docks.reveal = None;
    }

    pub(crate) fn pause_folder(&mut self, path: PathBuf) {
        if !path.is_absolute()
            || ws::remote(&path)
            || !self.roots.contains(&path)
            || self.navigation.paused.blocks(&path)
        {
            return;
        }
        if self.tree_busy.is_some() || self.review.applying {
            self.message = "File operation in progress".into();
            return;
        }
        self.clear_scope();
        let mut roots = self.navigation.paused.paths().to_vec();
        roots.push(path.clone());
        self.navigation.paused = ws::PausedFolders::new(roots);
        let paused = &self.navigation.paused;
        self.tree_focus = Some(path);
        self.tex.forget_paused(paused);
        self.dirs.retain(|dir, folder| {
            if paused.blocks(dir) {
                folder.token.stop();
                false
            } else {
                true
            }
        });
        // A Git command at a parent would still visit the paused subtree.
        self.repos.retain(|root, _| !paused.intersects(root));
        self.git_refresh
            .queued
            .retain(|root| !paused.intersects(root));
        self.git_refresh
            .discovering
            .retain(|dir, _| !paused.blocks(dir));
        self.git_refresh.running.retain(|root, token| {
            if paused.intersects(root) {
                token.stop();
                false
            } else {
                true
            }
        });
        if self
            .history
            .as_ref()
            .is_some_and(|h| paused.intersects(&h.root))
        {
            self.history = None;
        }
        self.tree.rebuild(&self.roots, &self.dirs);
        self.sync_watch();
        self.message = "Folder paused · open tabs kept".into();
    }

    pub(crate) fn resume_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(blocker) = self.navigation.paused.ancestor(&path) else {
            return;
        };
        if blocker != &path {
            self.prompt_resume(&path);
            return;
        }
        if self.review.applying || self.tree_busy.is_some() {
            self.message = "File operation in progress".into();
            return;
        }
        if !self.navigation.resuming.insert(path.clone()) {
            return;
        }
        // Don't block the event loop while an external disk wakes up. Do not
        // silently follow a replaced symlink to a different workspace.
        self.message = "Resuming folder…".into();
        let check = cx.background_executor().spawn(async move {
            let ok = ws::canonicalize(&path).is_ok_and(|resolved| resolved == path)
                && fs::read_dir(&path).is_ok();
            (path, ok)
        });
        cx.spawn(async move |this, cx| {
            let (path, ok) = check.await;
            let _ = this.update(cx, |v, cx| {
                if !v.navigation.resuming.remove(&path)
                    || !v.roots.contains(&path)
                    || v.navigation.paused.ancestor(&path) != Some(&path)
                {
                    return;
                }
                if !ok {
                    v.message = "Folder unavailable · still paused".into();
                } else if v.review.applying || v.tree_busy.is_some() {
                    v.message = "File operation in progress".into();
                } else {
                    v.forget_pause(&path);
                    v.review.clear();
                    v.review.paths.invalidate();
                    v.message = "Folder resumed".into();
                    v.tree_focus = Some(path.clone());
                    for p in v.roots.clone().into_iter().filter(|r| r.starts_with(&path)) {
                        if !v.navigation.paused.blocks(&p) {
                            v.read_dir(p)
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn forget_pause(&mut self, path: &Path) {
        self.navigation.resuming.remove(path);
        let paths = self.navigation.paused.paths();
        if paths.iter().any(|p| p == path) {
            self.navigation.paused = ws::PausedFolders::new(
                paths
                    .iter()
                    .filter(|p| p.as_path() != path)
                    .cloned()
                    .collect(),
            );
        }
    }
}
