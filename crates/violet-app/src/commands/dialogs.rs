//! A confirmation is scoped to the document version or job that requested it.
use super::*;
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

impl Violet {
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
    pub(super) fn reload_discard(&mut self, p: PathBuf) {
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
}
