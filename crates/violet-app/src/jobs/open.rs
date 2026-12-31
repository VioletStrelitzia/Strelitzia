//! Explicit files, dropped items and recovered drafts share the open queue.
use super::*;

impl Violet {
    pub fn recover_drafts(&mut self) {
        let resume = self.config.restore_session;
        let probe = self.config.trace_probe();
        self.jobs.submit(true, move |s| {
            let dir = ws::state_dir();
            let session = resume.then(|| session::Session::read(&dir)).flatten();
            for path in ws::drafts(&dir) {
                // The draft stays intact and will be offered on opening the
                // file after resuming. Don't wake an offline filesystem.
                if session.as_ref().is_some_and(|s| s.paused_path(&path)) {
                    continue;
                }
                // Opening a draft must never silently reconnect to a remote host.
                if ws::remote(&path) || path.metadata().is_ok_and(|m| is_running_binary(&path, &m))
                {
                    continue;
                }
                let result = (|| -> anyhow::Result<_> {
                    let Some((text, hash)) = ws::restore_exact(&dir, &path)? else {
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
                let _ = s.send_blocking(Event::Session(session));
            }
        });
    }
    pub fn open(&mut self, p: PathBuf, line: Option<usize>, split: bool, preview: bool) {
        if !self.docs.contains_key(&p) && self.prompt_resume(&p) {
            return;
        }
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
    pub(crate) fn open_resolved(
        &mut self,
        path: PathBuf,
        line: Option<usize>,
        split: bool,
        preview: bool,
    ) {
        self.open_at(path, line.into(), split, preview)
    }
    pub(crate) fn open_at(&mut self, path: PathBuf, at: OpenAt, split: bool, preview: bool) {
        if self.pending_save_as.contains(&path) {
            self.message = "File operation in progress".into();
            return;
        }
        self.open_id += 1;
        self.first_trace = None;
        if self.docs.contains_key(&path) {
            if !preview && self.preview.as_ref() == Some(&path) {
                self.preview = None;
            }
            self.show_loaded(path, at, split, true);
            return;
        }
        self.load_file(path, at, split, preview, self.open_id);
    }
    pub(super) fn editing_value(&self) -> bool {
        self.palette
            .as_ref()
            .is_some_and(|p| matches!(p.kind, commands::Kind::Value(_) | commands::Kind::Comment))
    }
    pub(super) fn drop_blocked(&self) -> bool {
        self.dialog.is_some()
            || self.remote.attempt.is_some()
            || self.settings.row.is_some()
            || self.ime.is_some()
            || self.tree_busy.is_some()
            || self.enlarged.is_some()
            || self
                .palette
                .as_ref()
                .is_some_and(|p| matches!(p.kind, commands::Kind::Connect))
    }
    pub(crate) fn open_dropped(&mut self, entries: Vec<(PathBuf, bool)>, skipped: usize) {
        for (path, dir) in entries {
            if dir {
                self.docks.show(Side::Files);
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
    pub(crate) fn drop_paths(
        &mut self,
        input: &gpui::ExternalPaths,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.drop_blocked() {
            return;
        }
        if input.paths().len() > 32 {
            self.message = "Drop up to 32 items at a time".into();
        } else {
            // A form with an edit must survive until the targets are resolved.
            if !self.editing_value() {
                self.dismiss();
            }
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
}
