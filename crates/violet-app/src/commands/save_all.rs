//! A click authorizes only the dirty versions shown at that moment.
//! Preserve every tab until all destinations have acknowledged their writes.
use super::*;
use std::collections::VecDeque;

struct Ticket {
    path: PathBuf,
    generation: u64,
    serial: u64,
}

pub(crate) struct SaveAll {
    id: u64,
    entries: VecDeque<Ticket>,
    pub total: usize,
    quit: bool,
}

impl SaveAll {
    pub fn position(&self) -> Option<(usize, &Path)> {
        self.entries
            .front()
            .map(|e| (self.total - self.entries.len() + 1, e.path.as_path()))
    }
    pub fn number(&self) -> u64 {
        self.id
    }
}
impl Violet {
    pub(crate) fn start_save_all(&mut self, quit: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.save_all.is_some()
            || self.close_after_save.is_some()
            || self.docs.values().any(|d| d.save.is_some())
            || self.tree_busy.is_some()
            || self.review.applying
        {
            self.message = "A file operation is in progress. Try again shortly.".into();
            cx.notify();
            return;
        }
        let entries = self
            .tabs
            .iter()
            .filter_map(|path| {
                let d = self.docs.get(path)?;
                d.unsaved().then(|| Ticket {
                    path: path.clone(),
                    generation: d.generation,
                    serial: d.buffer.serial(),
                })
            })
            .collect::<VecDeque<_>>();
        self.serial += 1;
        self.save_all = Some(SaveAll {
            id: self.serial,
            total: entries.len(),
            entries,
            quit,
        });
        self.next_save(w, cx);
    }
    pub(crate) fn stop_saving(&mut self) {
        self.save_all = None;
        if matches!(self.dialog, Some(Dialog::Saving)) {
            self.dialog = None
        }
    }
    fn next_save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(batch) = self.save_all.as_ref() else {
            return;
        };
        let Some(ticket) = batch.entries.front() else {
            let quit = batch.quit;
            self.stop_saving();
            if self.docs.values().any(FileDoc::unsaved) {
                self.message = "There are newer changes. Review before saving again.".into();
            } else {
                self.message = "All changes saved".into();
                if quit && self.may_quit(cx) {
                    w.remove_window()
                }
            }
            return;
        };
        let path = ticket.path.clone();
        if !self.docs.get(&path).is_some_and(|d| {
            d.generation == ticket.generation
                && d.buffer.serial() == ticket.serial
                && !d.readonly
                && d.save.is_none()
        }) {
            self.stop_saving();
            self.message = "Document changed. Saving stopped.".into();
            return;
        }
        self.open_dialog(Dialog::Saving);
        if untitled(&path) || ws::archive_name(&path).is_some() {
            self.prompt_save(path, false, cx);
            return;
        }
        self.save_file(path.clone(), path.clone(), None);
        if self.docs.get(&path).is_none_or(|d| d.save.is_none()) {
            self.stop_saving();
        }
    }
    pub(crate) fn saved_in_batch(
        &mut self,
        src: &Path,
        dest: &Path,
        generation: u64,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(batch) = self.save_all.as_mut() else {
            return;
        };
        let Some(ticket) = batch.entries.front() else {
            return;
        };
        if ticket.path != src || ticket.generation != generation {
            return;
        }
        let clean = self.docs.get(dest).is_some_and(|d| {
            d.generation == generation
                && d.save.is_none()
                && !d.unsaved()
                && !d.conflict
                && d.buffer.serial() == ticket.serial
        });
        if !clean || !matches!(self.dialog, Some(Dialog::Saving)) {
            self.stop_saving();
            return;
        }
        batch.entries.pop_front();
        self.next_save(w, cx);
    }
}
