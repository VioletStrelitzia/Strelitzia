//! The comment editor owns an immutable target. A later page, tab, or text
//! selection can never redirect the write to a different passage.
use super::*;
use commands::Kind;

pub(crate) struct Draft {
    pub note: Note,
    version: ws::review::Version,
}

impl Violet {
    pub(crate) fn export_notes(&mut self) {
        let Some(r) = self.reading() else { return };
        if r.notes.entries.is_empty() || r.saving {
            self.message = if r.saving {
                "Saving…"
            } else {
                "No annotations yet"
            }
            .into();
            return;
        }
        let notes = r.notes.clone();
        let title = r
            .book
            .as_ref()
            .map_or_else(|| filename(&self.pane().path), |b| b.title.clone());
        let chapters = r.book.as_ref().is_some_and(|b| b.format != "CBZ");
        let unit = self
            .tr(if chapters { "Chapter" } else { "Page" })
            .to_owned();
        let version = self.current().version();
        if !self.jobs.submit(false, move |out| {
            let text = notes.markdown(&title, &unit);
            let _ = out.send_blocking(Event::EditableCopy(version, "annotations.md", text));
        }) {
            self.message = "File queue busy".into()
        }
    }

    pub(crate) fn focus_note(&mut self, index: Option<usize>) {
        let Some(p) = self.panes.get(self.active) else {
            return;
        };
        let Some(r) = self.docs.get_mut(&p.path).and_then(|d| d.reading.as_mut()) else {
            return;
        };
        r.focus = index;
        if let Some(i) = index
            && r.notes.entries.len() > 1
        {
            let i = i.min(r.notes.entries.len() - 2);
            self.docks
                .note_scroll
                .get_or_insert_default()
                .scroll_to_item(i, gpui::ScrollStrategy::Top);
        }
    }

    pub(crate) fn clicked_note(&self, drag: Drag) -> Option<u64> {
        let reader = self.reading()?;
        let contains = |(x, y): (f32, f32), [l, t, r, b]: [f32; 4]| {
            (l..=r).contains(&x) && (t..=b).contains(&y)
        };
        let notes = reader.notes.on(reader.unit);
        let selected = match drag {
            Drag::Select(i) if i == self.active => {
                let r = self.pane().sel.last()?.range();
                if !r.is_empty() {
                    return None;
                }
                notes
                    .iter()
                    .rev()
                    .find(|n| matches!(&n.anchor,Anchor::Text(range) if range.contains(&r.start)))
            }
            Drag::Pdf => {
                let at = self.pdf_click()?;
                notes.iter().rev().find(|n|matches!(&n.anchor,Anchor::Pdf(boxes) if boxes.iter().any(|b|contains(at,*b))))
            }
            Drag::Illustration(i) if i == self.active => {
                let (key, region) = reader.image.as_ref()?;
                let click = region.click()?;
                notes.iter().rev().find(|n|matches!(n.anchor,Anchor::Image{at,rect} if at==*key && contains(click,rect)))
            }
            _ => None,
        };
        selected.map(|n| n.id)
    }

    pub(crate) fn reveal_note(&mut self, id: u64) {
        let Some(i) = self
            .reading()
            .and_then(|r| r.notes.entries.iter().position(|n| n.id == id))
        else {
            return;
        };
        self.focus_note(Some(i));
        self.docks.notes = true;
        self.docks.outline = true;
        self.docks.close_left_drawer();
    }

    pub(crate) fn notes_open(&self) -> bool {
        self.docks.outline && self.docks.notes && self.reading().is_some()
    }
    pub(crate) fn toggle_notes(&mut self) {
        if self.reading().is_some() {
            self.docks.outline = !self.notes_open();
            self.docks.notes = self.docks.outline;
            if self.docks.notes {
                let r = self.reading().unwrap();
                let i = r.focus.or_else(|| {
                    let index = r.notes.entries.partition_point(|n| n.unit < r.unit);
                    (index < r.notes.entries.len()).then_some(index)
                });
                if let Some(i) = i {
                    self.focus_note(Some(i));
                }
            }
            self.docks.close_left_drawer();
        }
    }
    pub(super) fn selected_passage(&self) -> Result<(Anchor, String)> {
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
        if let Some(selected) = existing
            && !comment
        {
            let id = selected.id;
            self.reveal_note(id);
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
        if note.id != 0 {
            self.reveal_note(note.id);
        }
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
                    let focus = if notes.entries.len() > r.notes.entries.len() {
                        notes
                            .entries
                            .iter()
                            .enumerate()
                            .max_by_key(|(_, n)| n.id)
                            .map(|(i, _)| i)
                    } else {
                        r.focus
                            .and_then(|i| r.notes.entries.get(i))
                            .and_then(|old| notes.entries.iter().position(|n| n.id == old.id))
                    };
                    r.focus = focus;
                    if let Some(i) = focus
                        && active
                        && notes.entries.len() > 1
                        && let Some(scroll) = &self.docks.note_scroll
                    {
                        scroll.scroll_to_item(
                            i.min(notes.entries.len() - 2),
                            gpui::ScrollStrategy::Top,
                        );
                    }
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
                let index = self.reading().and_then(|r| r.focus);
                self.focus_note(index);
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
            "cite" => self.cite(Some(&note), cx),
            "edit" => self.edit_comment(note, cx),
            "color" => {
                note.color = (note.color + 1) % 4;
                self.change_note(NoteChange::Upsert(note), false);
            }
            "remove" => self.open_dialog(Dialog::DeleteNote(self.current().version(), id)),
            _ => {
                let is_book = reader.book.is_some();
                self.reveal_note(id);
                if is_book {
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
                    let region = match &note.anchor {
                        Anchor::Pdf(rows) => rows.first().copied(),
                        _ => None,
                    };
                    self.visit_pdf_location(note.unit + 1, region, w);
                }
                self.docks.close_drawers();
            }
        }
        cx.notify();
    }
}
