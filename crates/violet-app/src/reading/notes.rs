//! The comment editor owns an immutable target. A later page, tab, or text
//! selection can never redirect the write to a different passage.
use super::*;
use commands::Kind;

pub(crate) struct Draft {
    pub note: Note,
    version: ws::review::Version,
}

impl Violet {
    pub(crate) fn notes_open(&self) -> bool {
        self.docks.outline && self.docks.notes && self.reading().is_some()
    }
    pub(crate) fn toggle_notes(&mut self) {
        if self.reading().is_some() {
            self.docks.outline = !self.notes_open();
            self.docks.notes = self.docks.outline;
            self.docks.close_left_drawer();
        }
    }
    fn selected_passage(&self) -> Result<(Anchor, String)> {
        if tex::is_pdf(&self.pane().path) {
            return self.pdf_passage();
        }
        let doc = self.current();
        if let Some((at, region)) = doc.reading.as_ref().and_then(|r| r.image.as_ref())
            && let Some(rect) = region.rect()
        {
            return Ok((
                Anchor::Image { at: *at, rect },
                self.tr("Selected area").into(),
            ));
        }
        let range = self.pane().sel.last().unwrap().range();
        let range = if range.is_empty() {
            self.pane().highlight.clone().unwrap_or(range)
        } else {
            range
        };
        if range.is_empty() {
            return Ok((Anchor::Page, String::new()));
        }
        let quoted = doc
            .buffer
            .text()
            .byte_slice(range.clone())
            .chars()
            .take(320)
            .collect();
        Ok((Anchor::Text(range), quoted))
    }
    pub(crate) fn annotate(&mut self, comment: bool, cx: &mut Context<Self>) {
        let Some(r) = self.reading() else { return };
        if r.busy() || r.saving {
            self.message = "Please wait…".into();
            return;
        }
        let (anchor, quote) = match self.selected_passage() {
            Ok(a) => a,
            Err(e) => {
                self.message = e.to_string();
                return;
            }
        };
        if !comment && anchor == Anchor::Page {
            self.message = if r.book.is_some() {
                "Select a passage to highlight"
            } else {
                "Select text or drag a box on the PDF"
            }
            .into();
            return;
        }
        let existing = r
            .notes
            .on(r.unit)
            .iter()
            .find(|n| n.anchor == anchor && anchor != Anchor::Page);
        if existing.is_some() && !comment {
            self.docks.notes = true;
            self.docks.outline = true;
            return;
        }
        let note = existing.cloned().unwrap_or(Note {
            id: 0,
            unit: r.unit,
            anchor,
            quote,
            comment: String::new(),
            color: 0,
        });
        if comment {
            self.edit_comment(note, cx);
        } else {
            self.change_note(NoteChange::Upsert(note), false);
        }
    }

    pub(crate) fn edit_comment(&mut self, note: Note, cx: &mut Context<Self>) {
        let version = self.current().version();
        self.palette(Kind::Comment, cx);
        let p = self.palette.as_mut().unwrap();
        p.message = Some(Box::new(trajectory::Body::wrapped()));
        p.fields[0] = Buffer::new(Rope::from_str(&note.comment));
        p.sel[0] = Selection::at(note.comment.len());
        p.annotation = Some(Box::new(Draft { note, version }));
    }
    pub(crate) fn commit_note(&mut self) {
        let Some(p) = self.palette.as_ref() else {
            return;
        };
        let Some(draft) = &p.annotation else { return };
        if self.panes.is_empty() || self.current().version() != draft.version {
            self.note_error("Document changed".into(), true);
            return;
        }
        let mut note = draft.note.clone();
        note.comment = p.query();
        if note.comment.trim().is_empty() && note.anchor == Anchor::Page {
            self.note_error("Enter a comment".into(), true);
            return;
        }
        if note.comment.len() > COMMENT_LIMIT {
            self.note_error("Comment exceeds 16 KiB".into(), true);
            return;
        }
        self.change_note(NoteChange::Upsert(note), true);
    }

    fn note_error(&mut self, error: String, editor: bool) {
        if editor && let Some(p) = self.palette.as_mut() {
            p.note = error;
        } else {
            self.message = error;
        }
    }
    pub(crate) fn change_note(&mut self, change: NoteChange, editor: bool) {
        let Some(r) = self.reading() else { return };
        if r.saving || r.damaged {
            self.note_error(
                if r.damaged {
                    "Cannot read annotations. Original data preserved."
                } else {
                    "Saving…"
                }
                .into(),
                editor,
            );
            return;
        }
        let name = r.name.clone();
        let notes = r.notes.clone();
        if !self.jobs.submit(true, move |out| {
            let result = notes.write(&name, change).map_err(|e| e.to_string());
            let _ = out.send_blocking(Event::Reading(Box::new(Update::Saved {
                name,
                result,
                editor,
            })));
        }) {
            self.note_error("File queue busy".into(), editor);
            return;
        }
        let path = self.pane().path.clone();
        self.docs
            .get_mut(&path)
            .unwrap()
            .reading
            .as_mut()
            .unwrap()
            .saving = true;
        self.preview = None;
        if editor {
            self.open_dialog(Dialog::SavingNote);
        }
    }

    pub(super) fn notes_saved(&mut self, name: &str, result: Result<Notes, String>, editor: bool) {
        let active = self.reading().is_some_and(|r| r.name == name);
        let result = result.map(Arc::new);
        for doc in self.docs.values_mut() {
            if let Some(r) = &mut doc.reading
                && r.name == name
            {
                r.saving = false;
                if let Ok(notes) = &result {
                    r.notes = notes.clone();
                    r.index_notes();
                    doc.cache_weight =
                        doc.doc.cache_weight(doc.buffer.text().len_bytes()) + r.extra_bytes();
                }
            }
        }
        if editor && matches!(self.dialog, Some(Dialog::SavingNote)) {
            self.dialog = None;
        }
        if let Err(e) = result {
            self.note_error(e, editor);
            return;
        }
        if editor {
            self.dismiss();
        }
        if active {
            self.clear_pdf_selection();
            let p = self.pane_mut();
            p.sel = vec![Selection::at(p.cursor())];
            p.highlight = None;
            self.message = "Annotations saved locally".into();
            if editor {
                self.docks.outline = true;
                self.docks.notes = true;
                self.docks.close_left_drawer();
            }
        }
    }

    pub(crate) fn note_action(
        &mut self,
        id: u64,
        command: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(reader) = self.reading() else { return };
        let Some(mut note) = reader.notes.entries.iter().find(|n| n.id == id).cloned() else {
            return;
        };
        match command {
            "edit" => self.edit_comment(note, cx),
            "color" => {
                note.color = (note.color + 1) % 4;
                self.change_note(NoteChange::Upsert(note), false);
            }
            "remove" => self.open_dialog(Dialog::DeleteNote(self.current().version(), id)),
            _ => {
                if reader.book.is_some() {
                    let range = match note.anchor {
                        Anchor::Text(r) => r,
                        Anchor::Image { at, .. } => at..at,
                        _ => 0..0,
                    };
                    self.visit_chapter(
                        note.unit,
                        Destination {
                            range,
                            ..Default::default()
                        },
                    );
                } else {
                    self.visit_pdf_note(note.unit + 1, w);
                }
                self.docks.close_drawers();
            }
        }
        cx.notify();
    }
}
