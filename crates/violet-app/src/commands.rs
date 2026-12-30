use super::*;
use find::SearchAction;
use gpui::PathPromptOptions;

#[derive(Clone, Debug)]
pub enum Dialog {
    Delete(PathBuf, bool),
    Close(PathBuf),
    Quit,
    Conflict(PathBuf, Option<Digest>),
}
mod palette;
pub use palette::{Choice, Kind, Palette};

pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("quick", "Open file by name", "ctrl-p"),
    ("search", "Search in workspace", "ctrl-shift-f"),
    ("workspace-replace", "Replace in workspace", "ctrl-shift-h"),
    ("search-open", "Search in open files", "ctrl-alt-f"),
    ("open", "Open file…", "ctrl-o"),
    ("folder", "Add folder…", "ctrl-shift-o"),
    ("modules", "Offline modules", "ctrl-shift-m"),
    #[cfg(not(feature = "full"))]
    ("install-ssh", "Install SSH from path", "ctrl-alt-2"),
    #[cfg(not(feature = "full"))]
    (
        "install-trajectory",
        "Install trajectory from path",
        "ctrl-alt-1",
    ),
    ("ssh", "Add SSH workspace…", "ctrl-alt-o"),
    ("new", "New file in focused folder", "ctrl-n"),
    ("new-folder", "New folder in focused folder", ""),
    ("scratch", "New scratch document", "ctrl-alt-n"),
    ("save", "Save", "ctrl-s"),
    ("save-as", "Save as…", "ctrl-shift-s"),
    ("close", "Close tab", "ctrl-w"),
    ("reopen", "Reopen closed tab", "ctrl-shift-y"),
    ("pin", "Pin or unpin tab", "ctrl-shift-i"),
    ("workspaces", "Recent workspaces", "ctrl-alt-p"),
    ("find", "Find in document", "ctrl-f"),
    ("find-next", "Find next match", "f3"),
    ("find-previous", "Find previous match", "shift-f3"),
    ("replace", "Replace in document", "ctrl-h"),
    ("line", "Go to line", "ctrl-g"),
    ("edit", "Toggle live preview / source", "ctrl-e"),
    ("read", "Toggle reading mode", "ctrl-shift-e"),
    ("data", "Table / structure view", ""),
    ("trajectory", "Trajectory schema", "ctrl-shift-t"),
    ("trace-summary", "Trajectory statistics", "ctrl-alt-k"),
    ("trace-redact", "Redacted trajectory copy", ""),
    (
        "trace-compare",
        "Compare with previous trajectory",
        "ctrl-shift-k",
    ),
    ("events", "Search messages or #event", "ctrl-k"),
    ("split", "Split right", "ctrl-\\"),
    ("unsplit", "Close split", "ctrl-shift-\\"),
    ("back", "Go back", "alt-left"),
    ("forward", "Go forward", "alt-right"),
    ("sidebar", "Toggle sidebar", "ctrl-b"),
    ("outline", "Document outline", "ctrl-shift-b"),
    ("workspace-symbols", "Workspace symbols", "ctrl-t"),
    (
        "language-definition",
        "Ask configured server for definition",
        "",
    ),
    ("declarations", "Declaration candidates", "ctrl-f12"),
    ("references", "Find symbol references", "shift-f12"),
    ("backlinks", "Backlinks", "ctrl-shift-l"),
    ("broken-links", "Broken links", ""),
    ("symbols", "Go to symbol in file", "ctrl-r"),
    ("definition", "Find declaration in file", "f12"),
    ("complete", "Complete local word", "alt-/"),
    ("format", "Format selection or file", "ctrl-alt-i"),
    ("comment", "Toggle line comment", "ctrl-/"),
    ("bracket", "Jump to matching bracket", "ctrl-m"),
    ("syntax", "First syntax issue", "f8"),
    ("width", "Cycle reading width", "alt-w"),
    ("wrap", "Toggle word wrap", "alt-z"),
    ("theme", "Switch light / dark", "ctrl-alt-t"),
    (
        "settings",
        "Settings: language, theme, reading width",
        "ctrl-,",
    ),
    ("focus", "Toggle focus mode", "f11"),
    ("fold", "Fold / unfold block", "ctrl-shift-["),
    ("task", "Toggle Markdown task", "ctrl-enter"),
    (
        "table-insert-row",
        "Table: insert row below",
        "ctrl-alt-down",
    ),
    ("table-delete-row", "Table: remove current row", ""),
    (
        "table-insert-column",
        "Table: insert column right",
        "ctrl-alt-right",
    ),
    ("table-delete-column", "Table: remove current column", ""),
    ("undo", "Undo", "ctrl-z"),
    ("redo", "Redo", "ctrl-shift-z"),
    ("next", "Next tab", "ctrl-tab"),
    ("previous", "Previous tab", "ctrl-shift-tab"),
    ("files", "Files", "ctrl-1"),
    ("memory", "Document memory", "ctrl-alt-m"),
    ("git", "Git status", "ctrl-2"),
    ("git-diff", "Working changes", "ctrl-alt-d"),
    ("git-staged", "Staged changes", "ctrl-alt-shift-d"),
    ("disk-copy", "Compare with disk", ""),
    ("refresh", "Refresh workspace", "f5"),
    ("follow", "Follow log in a read-only tab", "ctrl-alt-l"),
    ("pause-log", "Pause / resume log", "ctrl-alt-space"),
    #[cfg(not(windows))]
    ("typeset", "Compile TeX / reload PDF", "ctrl-alt-b"),
    #[cfg(windows)]
    ("typeset", "Open companion PDF / reload PDF", "ctrl-alt-b"),
    #[cfg(not(windows))]
    ("sync-pdf", "Locate source in PDF", "ctrl-alt-j"),
    ("pdf-find", "Find PDF text", ""),
    ("pdf-contents", "PDF contents", ""),
    ("pdf-select", "Select PDF text", "ctrl-alt-q"),
    ("pdf-prev", "Previous PDF page", "ctrl-alt-pageup"),
    ("pdf-next", "Next PDF page", "ctrl-alt-pagedown"),
    ("pdf-out", "Zoom out PDF", "ctrl-alt--"),
    ("pdf-in", "Zoom in PDF", "ctrl-alt-="),
    ("pdf-fit", "Fit PDF page", "ctrl-alt-0"),
    ("pdf-close", "Close PDF preview", "ctrl-alt-w"),
    ("commands", "Command palette", "ctrl-shift-p"),
    ("next-page", "Next large-file chunk", "alt-pagedown"),
    ("prev-page", "Previous large-file chunk", "alt-pageup"),
    ("reload-pages", "Reload large file", "ctrl-alt-r"),
    ("quit", "Quit Violet", "ctrl-q"),
];
impl Violet {
    pub fn shortcut(&self, id: &str) -> String {
        self.config
            .keys
            .get(id)
            .map(String::as_str)
            .or_else(|| COMMANDS.iter().find(|c| c.0 == id).map(|c| c.2))
            .unwrap_or_default()
            .to_owned()
    }
    fn picker(&self, dirs: bool, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            directories: dirs,
            files: !dirs,
            multiple: true,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let paths = paths.await;
            let _ = this.update(cx, |v, cx| {
                match paths {
                    Ok(Ok(Some(paths))) => {
                        for p in paths {
                            if dirs {
                                v.add_root(p)
                            } else {
                                v.open(p, None, false, false)
                            }
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => v.message = "Could not open file picker".into(),
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub fn save_as(&self, path: PathBuf, cx: &mut Context<Self>) {
        let dir = path
            .parent()
            .filter(|p| p.is_absolute())
            .map(Path::to_owned)
            .or_else(|| self.roots.iter().find(|r| r.is_absolute()).cloned())
            .unwrap_or_else(root_dir);
        let name = if untitled(&path) {
            self.docs
                .get(&path)
                .and_then(|d| d.suggestion)
                .unwrap_or("Untitled.md")
                .into()
        } else {
            filename(ws::archive_name(&path).unwrap_or(&path))
        };
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let choice = rx.await;
            let _ = this.update(cx, |v, cx| {
                match choice {
                    Ok(Ok(Some(p))) => v.save_file(path, p, None),
                    Ok(Ok(None)) => {}
                    _ => v.message = "Could not open save dialog".into(),
                }
                cx.notify()
            });
        })
        .detach();
    }
    pub fn confirm_conflict(&mut self, p: PathBuf) {
        let generation = self.docs[&p].generation;
        if !self.jobs.files(ws::remote(&p), true, move |fs, s| {
            let hash = fs.fingerprint(&p).ok();
            let _ = s.send_blocking(Event::Conflict(p, generation, hash));
        }) {
            self.message = "Save queue full; retry".into()
        }
    }
    pub fn answer(&mut self, choice: &str, w: &mut Window, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match (dialog, choice) {
            (Dialog::Delete(path, dir), "Delete") => {
                let action = if dir {
                    ws::Action::DeleteFolder
                } else {
                    ws::Action::DeleteFile
                };
                self.apply_tree_action(action, path, "");
            }
            (Dialog::Close(p), "Discard") => self.close(&p, true),
            (Dialog::Close(p), "Save") => {
                if untitled(&p) || ws::archive_name(&p).is_some() {
                    self.save_as(p, cx)
                } else {
                    self.save_file(p.clone(), p.clone(), None);
                    if self.docs[&p].save.is_some() {
                        self.close_after_save = Some(p);
                    }
                }
            }
            (Dialog::Conflict(p, Some(hash)), "Overwrite") => {
                self.save_file(p.clone(), p, Some(hash))
            }
            (Dialog::Conflict(p, _), "Compare") => self.inspection(p, ws::GitView::Disk),
            (Dialog::Conflict(p, _), "Save as…") => self.save_as(p, cx),
            (Dialog::Conflict(p, _), "Reload") => self.reload_discard(p),
            (Dialog::Quit, "Discard all") => {
                self.remember_session();
                for (p, d) in &self.docs {
                    if d.unsaved() {
                        let _ = ws::journal(&ws::state_dir(), p, None);
                    }
                }
                w.remove_window()
            }
            _ => {}
        }
        cx.notify();
    }
    fn reload_discard(&mut self, p: PathBuf) {
        let generation = self.docs[&p].generation;
        let rev = self.docs[&p].buffer.revision();
        let probe = self.config.trace_probe();
        self.jobs.files(ws::remote(&p), true, move |fs, s| {
            let result = fs
                .load_document(&p, &Cancel::default(), &probe)
                .map_err(|e| e.to_string());
            let _ = s.send_blocking(Event::Reload(p, generation, rev, result));
        });
    }
    // hygiene: allow-long(reason="The command dispatcher maps a single command to one handler, with common focus and menu cleanup.")
    pub fn command(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        if matches!(id, "find-next" | "find-previous")
            && self.palette.as_ref().is_some_and(|p| p.kind.is_find())
        {
            self.cycle_result(id == "find-next");
            cx.notify();
            return;
        }
        if let Some(Kind::Value(edit)) = self.palette.as_ref().map(|p| p.kind) {
            if matches!(id, "undo" | "redo") {
                let p = self.palette.as_mut().unwrap();
                let mut sel = vec![p.sel[0]];
                p.fields[0].history(&mut sel, id == "redo");
                p.select(sel[0]);
                cx.notify();
                return;
            }
            if matches!(id, "save" | "save-as") && !self.commit_cell(edit, cx) {
                cx.notify();
                return;
            }
            if let Some(p) = self
                .palette
                .as_mut()
                .filter(|p| p.message.is_some() && p.fields[0].dirty())
            {
                p.note = "Apply or cancel the message first".into();
                cx.notify();
                return;
            }
        }
        self.ime = None;
        self.dismiss();
        self.message.clear();
        if id == "replace" && self.data_mode() && self.pane().mode != Mode::Reading {
            self.set_data_mode("source");
        }
        match id {
            "new" if self.roots.is_empty() => self.blank(),
            "new" => self.start_tree_entry(ws::Action::NewFile, cx),
            "new-folder" => self.start_tree_entry(ws::Action::NewFolder, cx),
            "scratch" => self.blank(),
            "open" => self.picker(false, cx),
            "folder" => self.picker(true, cx),
            "modules" => self.open_modules(),
            "install-ssh" => self.palette(Kind::Install(violet_modules::Kind::Ssh), cx),
            "install-trajectory" => {
                self.palette(Kind::Install(violet_modules::Kind::Trajectory), cx)
            }
            "ssh" if !modules::available(violet_modules::Kind::Ssh) => self.open_modules(),
            "trajectory" if !modules::available(violet_modules::Kind::Trajectory) => {
                self.open_modules()
            }
            "ssh" => self.palette(Kind::Connect, cx),
            "quit" => {
                if self.may_quit(cx) {
                    w.remove_window()
                }
            }
            "memory" => self.show_memory(),
            "settings" => {
                self.drag = None;
                self.settings.row = Some(0);
            }
            "theme" => self.set_theme(if self.theme.dark { "light" } else { "dark" }, w),
            "back" | "forward" => self.return_to(id == "forward"),
            "sidebar" => self.sidebar = !self.sidebar,
            "find" | "outline"
                if self
                    .panes
                    .get(self.active)
                    .is_some_and(|p| tex::is_pdf(&p.path)) =>
            {
                self.palette(
                    if id == "find" {
                        Kind::PdfFind
                    } else {
                        Kind::PdfOutline
                    },
                    cx,
                );
            }
            "pdf-find" | "pdf-contents"
                if self
                    .panes
                    .get(self.active)
                    .is_some_and(|p| self.showing_pdf(&p.path)) =>
            {
                self.palette(
                    if id == "pdf-find" {
                        Kind::PdfFind
                    } else {
                        Kind::PdfOutline
                    },
                    cx,
                );
            }
            "files" | "git" | "outline" => {
                self.sidebar = true;
                self.history = None;
                self.side = match id {
                    "git" => Side::Git,
                    "outline" => Side::Outline,
                    _ => Side::Files,
                };
                if self.side == Side::Git {
                    for p in self.roots.clone() {
                        self.refresh_git(p)
                    }
                }
            }
            "focus" => {
                self.zen = !self.zen;
                w.toggle_fullscreen()
            }
            "refresh" => {
                self.jobs.rescan();
            }
            "quick" => self.palette(Kind::Quick, cx),
            "workspaces" => self.palette(Kind::Workspaces, cx),
            "reopen" => self.reopen_closed(),
            "pin" if !self.panes.is_empty() => self.pin_tab(self.pane().path.clone()),
            "search" => self.palette(Kind::Search, cx),
            "workspace-replace" => self.palette(Kind::Batch, cx),
            "search-open" => self.palette(Kind::SearchOpen, cx),
            "commands" => self.palette(Kind::Commands, cx),
            "workspace-symbols" => self.symbols_query(false, cx),
            "broken-links" => self.navigate_notes(navigation::Request::Broken, cx),
            _ if self.panes.is_empty() => {}
            "language-definition" => self.language_definition(cx),
            "declarations" => self.symbols_query(true, cx),
            "git-diff" => self.inspect_file(ws::GitView::Changes),
            "git-staged" => self.inspect_file(ws::GitView::Staged),
            "disk-copy" => self.inspect_file(ws::GitView::Disk),
            "backlinks" => {
                self.navigate_notes(navigation::Request::Backlinks(self.pane().path.clone()), cx)
            }
            "references" => {
                let text = self.current().buffer.text();
                let name = text
                    .byte_slice(violet_document::code::identifier_at(
                        text,
                        self.pane().cursor(),
                    ))
                    .to_string();
                if !name.is_empty() {
                    self.review.query = ws::review::Query {
                        needle: name,
                        word: true,
                        ..Default::default()
                    };
                    self.review.case_override = Some(true);
                    self.begin_review(Kind::Search, None, cx);
                }
            }
            "trace-redact" | "trace-summary" if self.data_mode() => {
                self.summarize_trace(id == "trace-redact")
            }
            "trace-compare" if self.data_mode() && self.current().timeline().is_some() => {
                self.compare_trace(cx)
            }
            "events" if self.data_mode() && self.current().timeline().is_some() => {
                self.palette(Kind::Events(self.current().version()), cx);
            }
            "trajectory" if self.current().supports_traces() => self.palette(Kind::Schemas, cx),
            "symbols" | "definition" | "complete" | "comment" | "bracket" | "syntax" => {
                self.code_action(id, cx)
            }
            "format" => self.format_selection(),
            "follow" => self.follow_log(cx),
            "pause-log" => self.pause_log(),
            "pdf-select" | "typeset" | "sync-pdf" | "pdf-prev" | "pdf-next" | "pdf-out"
            | "pdf-in" | "pdf-fit" | "pdf-close" => self.pdf_command(id, w),
            "find-next" | "find-previous" if self.find.query.is_empty() => {
                self.palette(Kind::Find, cx)
            }
            "find-next" => self.start_search(SearchAction::Next),
            "find-previous" => self.start_search(SearchAction::Previous),
            "find" | "replace" | "line" => self.palette(
                match id {
                    "find" => Kind::Find,
                    "line" => Kind::Line,
                    _ => Kind::Replace,
                },
                cx,
            ),
            "close" => self.close(&self.pane().path.clone(), false),
            "save" | "save-as" => {
                let path = self.pane().path.clone();
                if self.current().readonly {
                    self.message = "Read only".into()
                } else if id == "save-as" || untitled(&path) || ws::archive_name(&path).is_some() {
                    self.save_as(path, cx)
                } else {
                    self.save_file(path.clone(), path, None)
                }
            }
            "undo" | "redo" => {
                if self.writable() {
                    let pane = &mut self.panes[self.active];
                    let changes = self
                        .docs
                        .get_mut(&pane.path)
                        .unwrap()
                        .buffer
                        .history(&mut pane.sel, id == "redo");
                    self.after_edit(changes, cx)
                }
            }
            "next" | "previous" => {
                let at = self
                    .tabs
                    .iter()
                    .position(|p| *p == self.pane().path)
                    .unwrap_or_default();
                let n = self.tabs.len();
                let idx = (at + if id == "next" { 1 } else { n - 1 }) % n;
                self.switch(self.tabs[idx].clone(), None, false, true);
                if n > 2 && self.pane().path == self.tabs[idx] {
                    self.prepare_neighbor((idx + if id == "next" { 1 } else { n - 1 }) % n, cx);
                }
            }
            "split" => {
                if self.panes.len() == 1 {
                    self.switch(self.pane().path.clone(), None, true, false)
                } else {
                    self.active = 1 - self.active
                }
            }
            "unsplit" => {
                if self.panes.len() == 2 {
                    self.panes.remove(self.active);
                    self.active = 0;
                    self.trim_inactive();
                }
            }
            "wrap" if self.pane().mode == Mode::Source => {
                self.pane_mut().view.toggle_wrap();
            }
            "width" => {
                let width = self.pane().view.width.next();
                self.set_reading_width(width);
                self.message = match width {
                    Width::Focus => "Focused column",
                    Width::Full => "Full width",
                    Width::Fluid => "Fluid width",
                }
                .into()
            }
            "task"
            | "table-insert-row"
            | "table-delete-row"
            | "table-insert-column"
            | "table-delete-column" => {
                if !self.writing_command(id, cx) {
                    self.message = "Place the caret on a list item".into()
                }
            }
            "fold" => {
                let n = self
                    .current()
                    .buffer
                    .text()
                    .byte_to_line(self.pane().cursor());
                self.fold(n)
            }
            "read" | "edit" | "source" | "data" if self.current().template().is_some() => {
                self.set_data_mode(id)
            }
            "read" | "edit" | "source" | "live" => {
                if self.current().rich(&self.pane().path) {
                    let standalone = matches!(self.current().analysis, Analysis::Mermaid);
                    let pane = self.pane_mut();
                    pane.mode = match (id, pane.mode) {
                        ("read" | "edit", Mode::Source) if standalone => Mode::Reading,
                        _ if standalone => Mode::Source,
                        ("read", Mode::Reading) => Mode::Live,
                        ("read", _) => Mode::Reading,
                        ("source", _) | ("edit", Mode::Live) => Mode::Source,
                        _ => Mode::Live,
                    };
                    pane.view.x = 0.;
                    pane.view.invalidate();
                    let mode = pane.mode;
                    if !standalone && mode != Mode::Source {
                        self.markdown_mode.selected = Some(mode);
                    }
                }
            }
            "prev-page" | "next-page" => {
                self.request_chunk(self.active, id == "next-page", true);
            }
            "reload-pages" if self.current().pages.is_some() && !self.current().unsaved() => {
                self.reload_discard(self.pane().path.clone());
            }
            _ => {}
        }
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    pub fn fold(&mut self, n: usize) {
        if let Some(reader) = self.pane().reader.as_ref() {
            use trajectory::Filter;
            self.trace_filter(if reader.filter == Filter::Turns {
                Filter::All
            } else {
                Filter::Turns
            });
            return;
        }
        let doc = self.current().doc.clone();
        let p = self.pane_mut();
        p.view.toggle_fold(&doc, n);
        p.view.follow = false;
    }
}
