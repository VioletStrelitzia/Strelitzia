//! Only keep a snapshot when the user explicitly saves again. A Rope clone
//! shares unchanged chunks, even for a large trajectory. Never sample the
//! editor when the previous write finishes: it may already contain new edits.
use super::*;
#[cfg(test)]
mod tests;

impl Violet {
    /// A clean buffer can still have an older crash-recovery draft on disk.
    /// Send removals through the existing FIFO and wait asynchronously for
    /// the writer, including deletions requested by tabs that already closed.
    pub(crate) fn end_session(&mut self, discard: bool, cx: &mut Context<Self>) -> bool {
        let mut remove = Vec::new();
        let mut discarded = Vec::new();
        for (path, doc) in &self.docs {
            if doc.unsaved() {
                if !discard {
                    return false;
                }
                discarded.push(doc.version());
            }
            if doc.drafted {
                remove.push(path.clone());
            }
        }
        if remove.is_empty() && self.jobs.writer.get().is_none() {
            self.remember_session();
            return true;
        }
        if self.jobs.write(Write::FinishDrafts(remove)) {
            self.open_dialog(Dialog::Finishing(discarded));
        } else {
            self.message = "Save queue full; retry".into();
        }
        cx.notify();
        false
    }

    pub(super) fn finish_quit(
        &mut self,
        result: Result<(), String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Dialog::Finishing(discarded)) = &self.dialog else {
            return;
        };
        let changed = self
            .docs
            .values()
            .any(|d| d.unsaved() && !discarded.contains(&d.version()));
        self.dialog = None;
        if let Err(e) = result {
            self.message = format!("{} · {e}", self.tr("Could not clear the recovery draft"));
        } else if changed {
            self.message = "There are newer changes. Review before saving again.".into();
        } else {
            self.remember_session();
            w.remove_window();
        }
        cx.notify();
    }
}

struct Snapshot {
    serial: u64,
    text: Rope,
}

pub(crate) struct Save {
    serial: u64,
    len: u64,
    local_in_place: bool,
    next: Option<Snapshot>,
}

#[derive(Clone, Copy)]
pub(crate) struct Unconfirmed {
    hash: Digest,
    serial: u64,
    len: u64,
}

impl Snapshot {
    fn capture(buffer: &Buffer) -> Self {
        Self {
            serial: buffer.serial(),
            text: buffer.text().clone(),
        }
    }

    fn submit(
        self,
        jobs: &Jobs,
        doc: &mut FileDoc,
        src: &Path,
        dest: &Path,
        expected: Option<Digest>,
    ) -> bool {
        debug_assert!(doc.save.is_none());
        let len = self.text.len_bytes() as u64 + if doc.bom { 3 } else { 0 };
        if !jobs.write(Write::Save {
            src: src.to_owned(),
            dest: dest.to_owned(),
            generation: doc.generation,
            serial: self.serial,
            rope: self.text,
            bom: doc.bom,
            expected,
        }) {
            return false;
        }
        doc.save = Some(Box::new(Save {
            serial: self.serial,
            len,
            local_in_place: src == dest && !ws::remote(dest),
            next: None,
        }));
        true
    }
}

impl Save {
    fn committed(self, doc: &mut FileDoc, hash: Digest) -> Option<Snapshot> {
        doc.unknown = None;
        doc.hash = hash;
        doc.len = self.len;
        doc.buffer.mark_saved(self.serial);
        doc.conflict = false;
        self.next
    }

    fn request(&mut self, buffer: &Buffer) {
        if self.local_in_place {
            // Undo can return to the in-flight serial. A new Ctrl+S then
            // supersedes any intermediate request without another write.
            self.next = (self.serial != buffer.serial()).then(|| Snapshot::capture(buffer));
        }
    }
}

impl Violet {
    pub(crate) fn save_file(&mut self, path: PathBuf, dest: PathBuf, force: Option<Digest>) {
        let save_as = path != dest;
        if save_as && (self.tabs.contains(&dest) || self.pending_save_as.contains(&dest)) {
            self.message = "File already open".into();
            return;
        }
        let Some(d) = self.docs.get_mut(&path) else {
            return;
        };
        if d.readonly {
            return;
        }
        if self
            .tree_busy
            .as_ref()
            .is_some_and(|p| path.starts_with(p) || dest.starts_with(p))
        {
            self.message = "File operation in progress".into();
            return;
        }
        if let Some(save) = &mut d.save {
            if !save_as && force.is_none() {
                save.request(&d.buffer);
            }
            self.message = "Saving…".into();
            return;
        }
        if let Some(sent) = d.unknown
            && !save_as
        {
            let generation = d.generation;
            self.message = if self.jobs.files(true, true, move |fs, out| {
                let result = fs.fingerprint(&path).map_err(|e| e.to_string());
                let _ = out.send_blocking(Event::Verified(path, generation, result));
            }) {
                d.save = Some(Box::new(Save {
                    serial: sent.serial,
                    len: sent.len,
                    local_in_place: false,
                    next: None,
                }));
                "Verifying last save…"
            } else {
                "File queue busy"
            }
            .into();
            return;
        }
        if d.conflict && force.is_none() && !save_as {
            self.confirm_conflict(path);
            return;
        }
        let expected = (!save_as).then_some(force.unwrap_or(d.hash));
        if Snapshot::capture(&d.buffer).submit(&self.jobs, d, &path, &dest, expected) {
            if save_as {
                self.pending_save_as.insert(dest);
            }
            self.message = "Saving…".into()
        } else {
            self.message = "Save queue full; retry".into()
        }
    }

    pub(super) fn verified(
        &mut self,
        path: PathBuf,
        g: u64,
        result: Result<Digest, String>,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.docs.get_mut(&path).filter(|d| d.generation == g) else {
            return;
        };
        let Some(sent) = d.unknown else { return };
        match result {
            Ok(hash) if hash == sent.hash => self.finish_save(
                path.clone(),
                path,
                g,
                sent.serial,
                Ok(SaveOutcome::Saved(hash)),
                cx,
            ),
            Ok(hash) => {
                d.save = None;
                d.unknown = None;
                d.conflict = hash != d.hash;
                if self.close_after_save.as_ref() == Some(&path) {
                    self.close_after_save = None;
                    self.navigation.closing.clear();
                }
                if d.conflict {
                    self.open_dialog(Dialog::Conflict(path, Some(hash)))
                } else {
                    self.message = "Previous save not applied; save again to retry".into()
                }
            }
            Err(e) => {
                d.save = None;
                if self.close_after_save.as_ref() == Some(&path) {
                    self.close_after_save = None;
                    self.navigation.closing.clear();
                }
                self.message = if self.chinese() {
                    format!("尚未核实保存结果：{e}")
                } else {
                    format!("Save still unverified: {e}")
                }
            }
        }
    }

    pub(super) fn finish_save(
        &mut self,
        src: PathBuf,
        dest: PathBuf,
        g: u64,
        serial: u64,
        result: Result<SaveOutcome, String>,
        cx: &mut Context<Self>,
    ) {
        if src != dest {
            self.pending_save_as.remove(&dest);
        }
        let Some(d) = self.docs.get_mut(&src).filter(|d| d.generation == g) else {
            return;
        };
        let Some(save) = d.save.take_if(|s| s.serial == serial) else {
            return;
        };
        match result {
            Ok(SaveOutcome::Unknown(hash)) => {
                d.drafted = true;
                d.unknown = Some(Unconfirmed {
                    hash,
                    serial,
                    len: save.len,
                });
                self.jobs.write(Write::Journal(
                    src.clone(),
                    Some((d.buffer.text().clone(), d.hash)),
                ));
                if self.close_after_save.as_ref() == Some(&src) {
                    self.close_after_save = None;
                    self.navigation.closing.clear();
                }
                self.message = "Save unconfirmed · save again to verify".into();
            }
            Ok(SaveOutcome::Saved(hash)) => {
                if let Some(next) = save.committed(d, hash) {
                    // Keep fingerprint protection across the handoff, even
                    // after an explicit overwrite of a previous conflict.
                    if next.submit(&self.jobs, d, &src, &dest, Some(hash)) {
                        self.message = "Saving…".into();
                        return;
                    }
                    if self.close_after_save.as_ref() == Some(&src) {
                        self.close_after_save = None;
                        self.navigation.closing.clear();
                    }
                    self.message = "Save queue full; retry".into();
                } else {
                    self.message = if d.buffer.dirty() {
                        "Saved · newer edits pending"
                    } else {
                        "Saved"
                    }
                    .into();
                }
                if ws::remote(&dest) {
                    let draft = d.buffer.dirty().then(|| (d.buffer.text().clone(), hash));
                    self.jobs.write(Write::Journal(src.clone(), draft));
                }
                d.drafted = ws::remote(&dest) && d.buffer.dirty();
                if src != dest {
                    self.rebind(&src, &dest);
                    self.sync_watch();
                }
                let d = self.docs.get_mut(&dest).unwrap();
                let dirty = d.buffer.dirty();
                let check_disk = d.pending_external_check;
                if !dirty {
                    d.changed = None;
                } else if d.changed.is_none() || src != dest {
                    d.changed = Some(Instant::now());
                    d.last_input = d.changed;
                    self.draft_timer(dest.clone(), g, cx);
                }
                if let Some(parent) = dest.parent() {
                    self.refresh_git(parent.into());
                }
                if self.close_after_save.as_ref() == Some(&src) {
                    self.close_after_save = None;
                    if !dirty {
                        self.close(&dest, false);
                        self.next_close();
                    } else {
                        self.navigation.closing.clear()
                    }
                }
                if check_disk {
                    self.check_external(&dest);
                }
            }
            Err(e) => {
                if self.close_after_save.as_ref() == Some(&src) {
                    self.close_after_save = None;
                    self.navigation.closing.clear();
                }
                if e == "File changed on disk" {
                    self.message = "Conflict · local changes preserved".into();
                    d.conflict = true;
                    self.confirm_conflict(src)
                } else {
                    self.message = e;
                }
            }
        }
    }
}
