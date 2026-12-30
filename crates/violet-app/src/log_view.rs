use super::*;
const LOG: &str = "\0violet-log";

pub(super) fn is_log(path: &Path) -> bool {
    path.starts_with(LOG)
}

pub(super) struct Follow {
    pub source: PathBuf,
    cancel: Cancel,
    tail: Option<ws::Tail>,
    running: bool,
    timer: Option<gpui::Task<()>>,
    idle: u8,
    pub error: Option<String>,
    pub paused: bool,
}

impl Drop for Follow {
    fn drop(&mut self) {
        self.cancel.stop();
    }
}

impl Violet {
    pub(super) fn follow_log(&mut self, cx: &mut Context<Self>) {
        let source = self.pane().path.clone();
        if is_log(&source) {
            self.close(&source, false);
            return;
        }
        if untitled(&source) || image(&source) || tex::is_pdf(&source) {
            self.message = "Open a text file first".into();
            return;
        }
        let key = Path::new(LOG)
            .join(self.current().generation.to_string())
            .join(format!("{} · tail", filename(&source)));
        if self.docs.contains_key(&key) {
            self.switch(key, None, false, true);
            return;
        }
        self.serial += 1;
        let mut doc = FileDoc::new(
            ws::Loaded {
                paged: false,
                path: key.clone(),
                rope: Rope::new(),
                hash: [0; 32],
                readonly: true,
                bom: false,
                offset: 0,
                len: 0,
            },
            self.serial,
            &self.config,
        );
        doc.log = Some(Box::new(Follow {
            source,
            cancel: Cancel::default(),
            tail: None,
            running: false,
            timer: None,
            idle: 0,
            error: None,
            paused: false,
        }));
        doc.analysis = Analysis::Plain;
        self.docs.insert(key.clone(), doc);
        self.switch(key, None, false, true);
        self.visible_logs(cx);
    }

    pub(super) fn pause_log(&mut self) {
        let key = &self.panes[self.active].path;
        if let Some(log) = self.docs.get_mut(key).and_then(|d| d.log.as_mut()) {
            log.paused = !log.paused;
            log.timer = None;
            log.idle = 0;
        }
    }

    pub(super) fn wake_logs(&mut self, paths: &HashSet<PathBuf>, cx: &mut Context<Self>) {
        for pane in &self.panes {
            if let Some(log) = self.docs.get_mut(&pane.path).and_then(|d| d.log.as_mut())
                && (paths.contains(&log.source) || paths.contains(Path::new("")))
            {
                log.timer = None;
                log.idle = 0;
            }
        }
        self.visible_logs(cx);
    }

    // At most one timer or read per visible log, even when both panes display it.
    pub(super) fn visible_logs(&mut self, cx: &mut Context<Self>) {
        if self.enlarged.is_some() {
            return;
        }
        for i in 0..self.panes.len() {
            let key = &self.panes[i].path;
            if !is_log(key) {
                continue;
            }
            let Some(doc) = self.docs.get_mut(key) else {
                continue;
            };
            let Some(log) = &mut doc.log else { continue };
            if log.paused || log.running || log.timer.is_some() {
                continue;
            }
            let generation = doc.generation;
            let source = log.source.clone();
            let cancel = log.cancel.clone();
            let old = log.tail.clone();
            let path = key.clone();
            log.running = self.jobs.files(ws::remote(&source), false, move |fs, out| {
                let result = fs
                    .poll_tail(&source, old.as_ref(), &cancel)
                    .map_err(|e| e.to_string());
                if !cancel.stopped() {
                    let _ = out.send_blocking(Event::Log(path, generation, result));
                }
            });
            if !log.running {
                self.schedule_log(key.clone(), cx);
            }
        }
    }

    fn schedule_log(&mut self, key: PathBuf, cx: &mut Context<Self>) {
        if !self.panes.iter().any(|p| p.path == key) {
            return;
        }
        let Some(log) = self.docs.get_mut(&key).and_then(|d| d.log.as_mut()) else {
            return;
        };
        if log.paused {
            return;
        }
        let delay = if ws::remote(&log.source) {
            1 << (log.idle / 3).min(3)
        } else {
            2
        };
        let wait = cx.background_executor().timer(Duration::from_secs(delay));
        log.timer = Some(cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |v, cx| {
                if let Some(log) = v.docs.get_mut(&key).and_then(|d| d.log.as_mut()) {
                    log.timer = None;
                    v.visible_logs(cx);
                }
            });
        }));
    }

    pub(super) fn log_result(
        &mut self,
        key: PathBuf,
        generation: u64,
        result: Result<Option<ws::Tail>, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(doc) = self
            .docs
            .get_mut(&key)
            .filter(|d| d.generation == generation)
        else {
            return;
        };
        let Some(log) = &mut doc.log else { return };
        log.running = false;
        if log.paused {
            return;
        }
        if result.is_ok() && log.error.take().is_some() {
            cx.notify();
        }
        match result {
            Ok(Some(f)) => {
                let changed = doc.len != f.len || doc.buffer.text() != &f.text;
                log.idle = if changed {
                    0
                } else {
                    log.idle.saturating_add(1)
                };
                log.tail = Some(f.clone());
                if !changed {
                    self.schedule_log(key, cx);
                    return;
                }
                doc.len = f.len;
                doc.offset = f.len.saturating_sub(f.text.len_bytes() as u64);
                doc.buffer = Buffer::new(f.text);
                doc.lines = doc.buffer.text().len_lines();
                let end = doc.buffer.text().len_bytes();
                self.serial += 1;
                doc.generation = self.serial;
                for pane in self.panes.iter_mut().filter(|p| p.path == key) {
                    pane.sel = vec![Selection::at(end)];
                    pane.highlight = None;
                    pane.view.invalidate();
                    pane.view.follow = true;
                }
                cx.notify();
            }
            Err(e) => {
                log.idle = log.idle.saturating_add(1);
                if log.error.as_ref() != Some(&e) {
                    log.error = Some(e);
                    cx.notify();
                }
            }
            Ok(None) => log.idle = log.idle.saturating_add(1),
        }
        self.schedule_log(key, cx);
    }
}
