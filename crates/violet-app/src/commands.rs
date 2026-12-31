use super::*;
use find::SearchAction;
use gpui::PathPromptOptions;

#[derive(Clone, Debug)]
pub(crate) enum AfterValue {
    Dismiss,
    Drop(Vec<(PathBuf, bool)>, usize),
    Close,
    Quit,
}

#[derive(Clone, Debug)]
pub(crate) enum Dialog {
    Finishing(Vec<ws::review::Version>),
    DeleteNote(ws::review::Version, u64),
    ChangedBook(ws::review::Version, violet_reader::Passage),
    SavingNote,
    DiscardNote(AfterValue),
    Run(Box<run::Check>),
    Preview(ws::review::Version, &'static str),
    Delete(PathBuf, bool),
    Close(PathBuf),
    Quit,
    Saving,
    About,
    SourceReplace,
    EraseMatches(u64, usize),
    EraseInFile(ws::review::Version, usize),
    PendingValue(AfterValue),
    Conflict(PathBuf, Option<Digest>),
}
mod save_all;
pub(crate) use save_all::SaveAll;

impl Dialog {
    pub(crate) fn choices(&self) -> &'static [&'static str] {
        match self {
            Self::SavingNote | Self::Finishing(_) => &["Saving…"],
            Self::ChangedBook(..) => &["Cancel", "Open location"],
            Self::DeleteNote(..) => &["Cancel", "Delete"],
            Self::DiscardNote(_) => &["Keep editing", "Discard"],
            Self::Preview(..) => &["Cancel", "Preview data"],
            Self::Run(c) if c.tool.is_none() => &["Cancel", "Modules and runtimes"],
            Self::Run(c) if c.install => &["Cancel", "Install and run"],
            Self::Run(_) => &["Cancel", "Run"],
            Self::Delete(..) => &["Cancel", "Delete"],
            Self::Close(_) => &["Cancel", "Discard", "Save"],
            Self::Quit => &["Discard all", "Cancel", "Save and quit"],
            Self::About => &["Close"],
            Self::Saving => &["Stop after this file"],
            Self::SourceReplace => &["Cancel", "Replace in source"],
            Self::EraseMatches(..) | Self::EraseInFile(..) => &["Cancel", "Remove matches"],
            Self::PendingValue(_) => &["Discard", "Keep editing", "Apply"],
            Self::Conflict(path, Some(_)) if path.is_absolute() => {
                &["Cancel", "Compare", "Reload", "Save as…", "Overwrite"]
            }
            Self::Conflict(_, Some(_)) => &["Cancel", "Reload", "Save as…", "Overwrite"],
            Self::Conflict(_, None) => &["Cancel", "Save as…"],
        }
    }
}
impl Violet {
    pub(crate) fn open_dialog(&mut self, dialog: Dialog) {
        self.popup = None;
        self.tree_menu = None;
        self.drag = None;
        self.dialog_index = match dialog {
            Dialog::Close(_) => 2,
            Dialog::Quit | Dialog::PendingValue(_) => 1,
            Dialog::SourceReplace => 1,
            _ => 0,
        };
        self.dialog = Some(dialog)
    }
}
mod palette;
pub use palette::{Choice, Kind, Palette};

mod catalog;
pub use catalog::{COMMANDS, Group, spec};
impl Violet {
    pub(crate) fn has_selection(&self) -> bool {
        self.panes
            .get(self.active)
            .is_some_and(|p| p.sel.iter().any(|s| !s.range().is_empty()))
    }
    pub fn shortcut(&self, id: &str) -> String {
        self.config
            .keys
            .get(id)
            .map(String::as_str)
            .or_else(|| spec(id).map(|c| c.chord))
            .unwrap_or_default()
            .to_owned()
    }
    pub(super) fn keys_label(&self, id: &str) -> String {
        let binding = self.shortcut(id);
        let mut tail = binding.as_str();
        let mut formatted = String::new();
        while let Some((part, rest)) = tail.split_once('-') {
            formatted.push_str(match part {
                "ctrl" => "Ctrl+",
                "alt" => "Alt+",
                "shift" => "Shift+",
                _ => break,
            });
            tail = rest;
        }
        formatted.push_str(&tail.to_uppercase());
        formatted
    }
    pub(super) fn hint(&self, id: &str, label: &str) -> String {
        let keys = self.keys_label(id);
        let text = self.tr(label);
        if keys.is_empty() {
            text.to_owned()
        } else {
            format!("{text}  ·  {keys}")
        }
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
                                v.open_recent_workspace(p)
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
        self.prompt_save(path, false, cx)
    }
    fn prompt_save(&self, path: PathBuf, close: bool, cx: &mut Context<Self>) {
        let generation = self.docs.get(&path).map(|d| d.generation);
        let batch = self.save_all.as_ref().map(SaveAll::number);
        let dir = path
            .parent()
            .filter(|p| p.is_absolute())
            .map(Path::to_owned)
            .or_else(|| {
                self.tree_focus.clone().filter(|focus| {
                    focus.is_absolute()
                        && !self.navigation.paused.blocks(focus)
                        && self.roots.iter().any(|r| focus.starts_with(r))
                })
            })
            .or_else(|| {
                self.roots
                    .iter()
                    .find(|r| r.is_absolute() && !self.navigation.paused.blocks(r))
                    .cloned()
            })
            .or_else(std::env::home_dir)
            .unwrap_or_else(root_dir);
        let name = if untitled(&path) {
            self.docs
                .get(&path)
                .and_then(|d| d.suggestion)
                .map_or_else(|| format!("{}.md", self.tab_title(&path)), str::to_owned)
        } else {
            filename(ws::archive_name(&path).unwrap_or(&path))
        };
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            let choice = rx.await;
            let _ = this.update(cx, |v, cx| {
                if batch != v.save_all.as_ref().map(SaveAll::number) {
                    return;
                }
                match choice {
                    Ok(Ok(Some(p)))
                        if generation.is_some()
                            && v.docs.get(&path).map(|d| d.generation) == generation =>
                    {
                        v.save_file(path.clone(), p, None);
                        if batch.is_some() && v.docs[&path].save.is_none() {
                            v.stop_saving()
                        }
                        if close && v.docs[&path].save.is_some() {
                            v.close_after_save = Some(path)
                        } else if close {
                            v.navigation.closing.clear()
                        }
                    }
                    result => {
                        if batch.is_some() {
                            v.stop_saving();
                            v.message = "Save cancelled. The window remains open.".into()
                        }
                        if close {
                            v.navigation.closing.clear()
                        }
                        if !matches!(result, Ok(Ok(None))) {
                            v.message = "Could not open save dialog".into()
                        }
                    }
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
    pub(crate) fn check_value(&mut self, after: AfterValue, cx: &mut Context<Self>) -> bool {
        if self
            .palette
            .as_ref()
            .is_some_and(|p| p.kind == Kind::Comment && p.fields[0].dirty())
        {
            self.open_dialog(Dialog::DiscardNote(after));
            cx.notify();
            return true;
        }
        if self
            .palette
            .as_ref()
            .is_some_and(|p| matches!(p.kind, Kind::Value(_)) && p.fields[0].dirty())
        {
            self.open_dialog(Dialog::PendingValue(after));
            cx.notify();
            return true;
        }
        false
    }
    pub(crate) fn cancel_value(&mut self, cx: &mut Context<Self>) {
        if !self.check_value(AfterValue::Dismiss, cx) {
            self.dismiss();
            cx.notify();
        }
    }
    pub fn answer(&mut self, choice: &str, w: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.dialog, Some(Dialog::SavingNote | Dialog::Finishing(_))) {
            return;
        }
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match (dialog, choice) {
            (Dialog::DiscardNote(after), "Discard") => {
                self.dismiss();
                match after {
                    AfterValue::Quit => self.command("quit", w, cx),
                    AfterValue::Close => self.command("close", w, cx),
                    AfterValue::Drop(entries, skipped) => self.open_dropped(entries, skipped),
                    AfterValue::Dismiss => {}
                }
            }
            (Dialog::ChangedBook(version, mut target), "Open location")
                if !self.panes.is_empty() && self.current().version() == version =>
            {
                target.source = None;
                target.mark = None;
                target.locator = None;
                let path = self.pane().path.clone();
                if let Some(r) = self.docs.get_mut(&path).and_then(|d| d.reading.as_mut()) {
                    r.jump = Some(target)
                }
            }
            (Dialog::DeleteNote(version, id), "Delete")
                if !self.panes.is_empty() && self.current().version() == version =>
            {
                self.change_note(reading::NoteChange::Delete(id), false)
            }
            (Dialog::Run(check), "Run" | "Install and run") => self.start_run(*check, cx),
            (Dialog::Run(_), "Modules and runtimes") => self.open_modules(),
            (Dialog::Preview(version, _), "Preview data") => self.approve_preview(version),
            (Dialog::PendingValue(after), action @ ("Discard" | "Apply")) => {
                if let Some(Kind::Value(edit)) = self.palette.as_ref().map(|p| p.kind) {
                    if action == "Apply" && !self.commit_cell(edit, cx) {
                        cx.notify();
                        return;
                    }
                    self.dismiss();
                    match after {
                        AfterValue::Quit => self.command("quit", w, cx),
                        AfterValue::Close => self.command("close", w, cx),
                        AfterValue::Drop(entries, skipped) => self.open_dropped(entries, skipped),
                        AfterValue::Dismiss => {}
                    }
                }
            }
            (Dialog::EraseInFile(version, n), "Remove matches") => {
                self.confirm_erase(version, n, cx)
            }
            (Dialog::Saving, _) => {
                self.stop_saving();
                self.message = "Remaining saves cancelled".into()
            }
            (Dialog::Quit, "Save and quit") => self.start_save_all(true, w, cx),
            (Dialog::EraseMatches(id, n), "Remove matches")
                if self.review.id == id && self.review.checked == n =>
            {
                self.stage_selected(cx)
            }
            (Dialog::SourceReplace, "Replace in source") if self.data_mode() && self.writable() => {
                self.set_data_mode("source");
                if self.palette.as_ref().is_some_and(|p| p.kind.is_find()) {
                    self.switch_find_mode(true, cx);
                } else {
                    self.palette(Kind::Replace, cx)
                }
            }
            (Dialog::Delete(path, dir), "Delete") => {
                let action = if dir {
                    ws::Action::DeleteFolder
                } else {
                    ws::Action::DeleteFile
                };
                self.apply_tree_action(action, path, "");
            }
            (Dialog::Close(p), "Discard") => {
                self.close(&p, true);
                self.next_close()
            }
            (Dialog::Close(_), "Cancel") => self.navigation.closing.clear(),
            (Dialog::Close(p), "Save") => {
                if untitled(&p) || ws::archive_name(&p).is_some() {
                    self.prompt_save(p, true, cx)
                } else {
                    self.save_file(p.clone(), p.clone(), None);
                    if self.docs[&p].save.is_some() {
                        self.close_after_save = Some(p);
                    } else {
                        self.navigation.closing.clear()
                    }
                }
            }
            (Dialog::Conflict(p, Some(hash)), "Overwrite") => {
                self.save_file(p.clone(), p, Some(hash))
            }
            (Dialog::Conflict(p, _), "Compare") => self.inspection(p, ws::GitView::Disk),
            (Dialog::Conflict(p, _), "Save as…") => self.save_as(p, cx),
            (Dialog::Conflict(p, _), "Reload") => self.reload_discard(p),
            (Dialog::Quit, "Discard all") if self.end_session(true, cx) => w.remove_window(),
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
        if self.dialog.is_some()
            || self.remote.attempt.is_some()
            || (id == "cite" && self.ime.is_some())
        {
            return;
        }
        if matches!(id, "undo" | "redo")
            && let Some(p) = self.palette.as_mut()
        {
            let ix = p.field;
            let mut selection = vec![p.sel[ix]];
            p.fields[ix].history(&mut selection, id == "redo");
            p.select(selection[0]);
            p.note.clear();
            if p.kind.review()
                || (ix == 0 && !matches!(p.kind, Kind::Value(_) | Kind::Comment | Kind::Connect))
            {
                self.update_query(cx);
            }
            w.notify_text_input_changed(&self.focus);
            cx.notify();
            return;
        }
        if self
            .palette
            .as_ref()
            .is_some_and(|p| p.kind == Kind::Connect)
        {
            return;
        }
        if matches!(id, "find" | "replace")
            && self.palette.as_ref().is_some_and(|p| p.kind.is_find())
        {
            self.switch_find_mode(id == "replace", cx);
            return;
        }
        if matches!(id, "find-next" | "find-previous")
            && self
                .palette
                .as_ref()
                .is_some_and(|p| p.kind.is_find() || p.kind == Kind::BookFind)
        {
            self.cycle_result(id == "find-next");
            cx.notify();
            return;
        }
        if matches!(id, "find-next" | "find-previous")
            && self.palette.is_none()
            && (self.repeat_book_match(Some(id == "find-next"))
                || self.repeat_review(id == "find-next"))
        {
            cx.notify();
            return;
        }
        if self
            .palette
            .as_ref()
            .is_some_and(|p| p.kind == Kind::Comment)
        {
            if id == "save" {
                self.commit_note();
                cx.notify();
                return;
            }
            if self.check_value(
                match id {
                    "close" => AfterValue::Close,
                    "quit" => AfterValue::Quit,
                    _ => AfterValue::Dismiss,
                },
                cx,
            ) {
                return;
            }
        }
        if let Some(Kind::Value(edit)) = self.palette.as_ref().map(|p| p.kind) {
            if matches!(id, "save" | "save-as" | "save-all") && !self.commit_cell(edit, cx) {
                cx.notify();
                return;
            }
            if self.check_value(
                match id {
                    "close" => AfterValue::Close,
                    "quit" => AfterValue::Quit,
                    _ => AfterValue::Dismiss,
                },
                cx,
            ) {
                return;
            }
        }
        self.ime = None;
        self.dismiss();
        self.message.clear();
        match id {
            "menu" => self.show_app_menu(commands::Group::File, cx),
            "examples" => self.palette(Kind::Examples, cx),
            "about" => self.open_dialog(Dialog::About),
            "save-all" => self.start_save_all(false, w, cx),
            "replace" if self.data_mode() => {
                if self.writable() {
                    self.open_dialog(Dialog::SourceReplace)
                } else {
                    self.message = "Read only".into()
                }
            }
            "new" if self.roots.is_empty() => self.blank(),
            "new" => self.start_tree_entry(ws::Action::NewFile, cx),
            "new-folder" => self.start_tree_entry(ws::Action::NewFolder, cx),
            "scratch" => self.blank(),
            "open" => self.picker(false, cx),
            "folder" => self.picker(true, cx),
            "sheet-list" | "sheet-prev" | "sheet-next" | "sheet-filter" | "sheet-copy"
            | "sheet-preview" => self.sheet_command(id, cx),
            "line" if self.sheet().is_some() => self.palette(Kind::Cell, cx),
            "modules" => self.open_modules(),
            "run-file" => self.offer_run(),
            "rerun" | "stop-run" | "run-output" | "run-copy" | "run-clear" | "run-close"
            | "run-input" | "run-eof" => self.console_command(id, cx),
            "install-ssh" => self.palette(Kind::Install(violet_modules::Kind::Ssh), cx),
            "install-trajectory" => {
                self.palette(Kind::Install(violet_modules::Kind::Trajectory), cx)
            }
            "trajectory" | "trace-view"
                if !modules::available(violet_modules::Kind::Trajectory) =>
            {
                self.open_modules()
            }
            "ssh" => self.remote_form(None, ws::Auth::Auto, cx),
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
            "sidebar" => self.docks.toggle_left(),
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
            "outline" if self.notes_open() => {
                self.docks.notes = false;
            }
            "outline" => {
                self.docks.notes = false;
                self.docks.toggle_outline();
            }
            "annotations" => self.toggle_notes(),
            "cite" => self.cite(None, cx),
            "export-notes" => self.export_notes(),
            "line" | "reading-go" if self.reading_units().is_some() => {
                self.palette(Kind::ReadingUnit, cx)
            }
            "highlight" | "add-note" => self.annotate(id == "add-note", cx),
            "book-prev" | "book-next" => self.turn_chapter(id == "book-next"),
            "find" | "book-find" | "find-next" | "find-previous" if self.book().is_some() => {
                self.palette(Kind::BookFind, cx)
            }
            "files" | "git" | "remote" => {
                self.history = None;
                if id == "remote" {
                    self.remote.ready();
                }
                self.docks.show(match id {
                    "git" => Side::Git,
                    "remote" => Side::Remote,
                    _ => Side::Files,
                });
                if self.docks.side == Side::Git {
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
            "document-menu" => {
                let bounds = self.pane().view.bounds;
                self.context_menu(
                    self.active,
                    gpui::point(bounds.left() + px(12.), bounds.top() + px(10.)),
                    false,
                    cx,
                )
            }
            "cut" | "copy" | "paste" | "select-all" => self.clipboard_action(id, cx),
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
                    self.review.target = ws::review::SearchTarget::Contents;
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
            "structure" if self.current().schema.is_some() => self.set_schema("json", cx),
            "structure" if self.current().template().is_some() => self.set_data_mode("data"),
            "trace-view" if self.current().schema.is_some() => self.set_data_mode("data"),
            "trace-view" if self.current().supports_traces() => self.auto_schema(cx),
            "trajectory" if self.current().supports_traces() => self.palette(Kind::Schemas, cx),
            "symbols" | "definition" | "complete" | "comment" | "bracket" | "syntax" => {
                self.code_action(id, cx)
            }
            "format" => self.format_selection(),
            "follow" => self.follow_log(cx),
            "pause-log" => self.pause_log(),
            "pdf-select" | "pdf-region" | "typeset" | "sync-pdf" | "pdf-prev" | "pdf-next"
            | "pdf-flow" | "pdf-out" | "pdf-in" | "pdf-fit" | "pdf-close" => {
                self.pdf_command(id, w)
            }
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
                let forward = id == "next";
                if let Some(idx) = self.adjacent_tab(at, forward) {
                    self.switch(self.tabs[idx].clone(), None, false, true);
                    if self.tabs.len() > 2
                        && self.pane().path == self.tabs[idx]
                        && let Some(next) = self.adjacent_tab(idx, forward)
                        && next != at
                    {
                        self.prepare_neighbor(next, cx);
                    }
                }
            }
            "split" if self.panes.len() == 1 && self.reading().is_some() => self.note_beside(),
            "split" => {
                if self.panes.len() == 1 {
                    self.switch(self.pane().path.clone(), None, true, false)
                } else {
                    self.active = 1 - self.active
                }
            }
            "unsplit" if self.panes.len() == 2 => self.close_pane(1 - self.active),
            "wrap" if self.pane().mode == Mode::Source => {
                self.pane_mut().view.toggle_wrap();
            }
            "width" | "book-width" => {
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
