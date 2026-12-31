//! Bind an explicit reading action to one local Markdown edit. A path is never
//! written to a note until it has a portable, escaped representation.
use super::*;
use violet_reader::{Locator, Passage, Unit};
use violet_workbench::{Capabilities, InsertTarget, TaskKey, citation, citation_target};

impl Reading {
    fn source_key(&self) -> Option<u64> {
        u64::from_str_radix(self.name.get(..16)?, 16).ok()
    }
    fn unit_kind(&self) -> Unit {
        if self.book.as_ref().is_some_and(|b| b.format != "CBZ") {
            Unit::Chapter
        } else {
            Unit::Page
        }
    }
}

impl Violet {
    fn citation_peer(&self) -> InsertTarget {
        let peer = self.panes.get(1 - self.active).map(|p| {
            let d = &self.docs[&p.path];
            Capabilities {
                markdown: markdown(&p.path),
                editable: !d.readonly
                    && d.pages.is_none()
                    && p.mode != Mode::Reading
                    && d.reading.is_none(),
                saving: d.save.is_some() || self.pending_save_as.contains(&p.path),
                conflicting: d.conflict || d.unknown.is_some(),
                remote: ws::remote(&p.path),
            }
        });
        citation_target(
            self.active,
            peer,
            self.ime.is_some()
                || self.tree_busy.is_some()
                || self.review.applying
                || self.save_all.is_some()
                || self.dialog.is_some()
                || self.palette.is_some()
                || self.settings.row.is_some(),
        )
    }

    /// Auto-bind only on an explicit insertion, and never edit an existing alias.
    fn portable_book(&mut self, book: &Path, note: Option<&Path>) -> Option<String> {
        if let Some(path) = citation::target(book, note, &self.roots, &self.config.libraries) {
            return Some(path);
        }
        let base = self
            .roots
            .iter()
            .filter(|root| root.is_absolute() && book.starts_with(root))
            .max_by_key(|p| p.components().count())
            .map(PathBuf::as_path)
            .or_else(|| book.parent())?
            .to_owned();
        let name = (1..=128)
            .map(|n| {
                if n == 1 {
                    "books".to_string()
                } else {
                    format!("books{n}")
                }
            })
            .find(|name| !self.config.libraries.contains_key(name))?;
        if base.to_str().is_none() || base.parent().is_none() {
            return None;
        }
        let link = citation::target(book, None, &[], &[(name.clone(), base.clone())].into())?;
        self.config.libraries.insert(name.clone(), base.clone());
        self.persist_setting(Some(settings::Change::Library(name, base)));
        Some(link)
    }

    pub(crate) fn cite(&mut self, chosen: Option<&Note>, cx: &mut Context<Self>) {
        let Some(reader) = self.reading() else { return };
        let peer = self.citation_peer();
        if reader.busy() || reader.saving || peer == InsertTarget::Busy {
            self.message = "Finish the edit or save before citing".into();
            return;
        }
        let book = self.pane().path.clone();
        let selected = if chosen.is_none() {
            match self.selected_passage() {
                Ok(s) => Some(s),
                Err(e) => {
                    self.message = e.to_string();
                    return;
                }
            }
        } else {
            None
        };
        let note = chosen.or_else(|| {
            let (anchor, _) = selected.as_ref()?;
            if anchor != &Anchor::Page {
                reader
                    .notes
                    .on(reader.unit)
                    .iter()
                    .find(|m| &m.anchor == anchor)
            } else {
                reader
                    .focus
                    .and_then(|i| reader.notes.entries.get(i))
                    .filter(|m| self.notes_open() && m.unit == reader.unit)
            }
        });
        let passage = Passage {
            number: note.map_or(reader.unit, |n| n.unit) + 1,
            unit: reader.unit_kind(),
            mark: note.map(|n| n.id),
            source: reader.source_key(),
            locator: note
                .map(|n| &n.anchor)
                .or_else(|| selected.as_ref().map(|s| &s.0))
                .and_then(Locator::for_anchor),
        };
        let title = reader
            .book
            .as_ref()
            .map_or_else(|| filename(&book), |b| b.title.clone());
        let caption = if self.chinese() {
            format!(
                "{title} · 第 {} {}",
                passage.number,
                if passage.unit == Unit::Page {
                    "页"
                } else {
                    "章"
                }
            )
        } else {
            format!(
                "{title} · {} {}",
                if passage.unit == Unit::Page {
                    "Page"
                } else {
                    "Chapter"
                },
                passage.number
            )
        };
        let excerpt = note
            .map(|m| m.quote.clone())
            .or_else(|| selected.map(|(_, s)| s))
            .unwrap_or_default();
        let comment = note.map(|m| m.comment.clone()).unwrap_or_default();
        let dest = if let InsertTarget::Existing(i) = peer {
            Some(self.panes[i].path.clone())
        } else {
            None
        };
        let Some(path) = self.portable_book(&book, dest.as_deref()) else {
            self.message = "Set a local book library in settings.toml".into();
            return;
        };
        let link = format!("{path}#{}", passage.fragment());
        if self.notes_open() {
            self.docks.outline = false;
        }
        match peer {
            InsertTarget::Existing(i) => {
                self.active = i;
                self.view_serial += 1;
            }
            InsertTarget::Draft => self.note_beside(),
            InsertTarget::Busy => return,
        }
        let nl = self.current().buffer.newline();
        let at = self.pane().cursor();
        let text = self.current().buffer.text();
        let mut payload = String::new();
        if at > 0 && text.byte(at - 1) != b'\n' {
            payload.push_str(nl)
        }
        payload.push_str(&citation::quote(&link, &caption, &excerpt, &comment, nl));
        if at < text.len_bytes() && !matches!(text.byte(at), b'\r' | b'\n') {
            payload.push_str(nl)
        }
        // Insert once, never replace the peer's selection or duplicate across its cursors.
        self.insert(Some(at..at), &payload, cx);
        if self.settings.error.is_none() {
            self.message = "Citation inserted · save the note when ready".into();
        }
        tracing::info!(work_citations = 1, "Inserted reading reference");
        cx.notify()
    }

    pub(crate) fn origin_current(&self, key: TaskKey) -> bool {
        self.open_id == key.request
            && self.ime.is_none()
            && self.dialog.is_none()
            && self.panes.get(self.active).is_some_and(|pane| {
                pane.id == key.view
                    && self
                        .docs
                        .get(&pane.path)
                        .is_some_and(|d| d.version() == key.document)
            })
    }

    pub(crate) fn follow_citation(&mut self, link: &str, cx: &mut Context<Self>) {
        let Some(resolved) =
            citation::resolve(link, &self.pane().path, &self.roots, &self.config.libraries)
        else {
            self.message = "Check the book link and local library mapping".into();
            return;
        };
        if !self.docs.contains_key(&resolved.path) && self.prompt_resume(&resolved.path) {
            return;
        }
        self.open_id += 1;
        let origin = TaskKey {
            view: self.pane().id,
            document: self.current().version(),
            request: self.open_id,
        };
        let pending = OpenAt::Reading {
            passage: resolved.passage,
            origin,
        };
        if self.docs.contains_key(&resolved.path) {
            self.show_loaded(resolved.path, pending, true, true);
            return;
        }
        let paused = self.navigation.paused.clone();
        let work = cx.background_executor().spawn(async move {
            let root = ws::canonicalize(&resolved.root).ok()?;
            if paused.blocks(&root) {
                return None;
            }
            let file = ws::canonicalize(&resolved.path).ok()?;
            (file.starts_with(&root)
                && !paused.blocks(&file)
                && file.is_file()
                && (tex::is_pdf(&file)
                    || violet_document::book::supported(&file)
                    || violet_document::book::is_palm_text(&file)))
            .then_some(file)
        });
        cx.spawn(async move |this, cx| {
            let dest = work.await;
            let _ = this.update(cx, |v, cx| {
                if !v.origin_current(origin) {
                    return;
                }
                if let Some(path) = dest {
                    if !v.prompt_resume(&path) && !v.pending_save_as.contains(&path) {
                        v.load_file(path, pending, true, false, origin.request);
                    }
                } else {
                    v.message = "Check the book link and local library mapping".into();
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn resolve_passage(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.reading() else { return };
        let Some(target) = r.jump else { return };
        let Some((_, total)) = self.reading_units() else {
            return;
        };
        let path = self.pane().path.clone();
        let wrong_source = target.source.is_some() && target.source != r.source_key();
        let wrong_unit = target.unit != r.unit_kind() || target.number > total;
        let note = target
            .mark
            .and_then(|id| r.notes.on(target.number - 1).iter().find(|n| n.id == id))
            .cloned();
        let is_book = r.book.is_some();
        self.docs
            .get_mut(&path)
            .unwrap()
            .reading
            .as_mut()
            .unwrap()
            .jump = None;
        if wrong_unit {
            self.message = "Book location is unavailable".into();
            return;
        }
        if wrong_source {
            self.open_dialog(Dialog::ChangedBook(self.current().version(), target));
            return;
        }
        if let Some(n) = note {
            self.note_action(n.id, "jump", w, cx);
        } else {
            if is_book {
                let mut destination = Destination::default();
                if let Some(Locator::Text(a, b)) = target.locator {
                    destination.range = a as usize..b as usize;
                }
                self.visit_chapter(target.number - 1, destination);
            } else {
                self.visit_pdf_location(target.number, target.locator.and_then(Locator::region), w);
            }
            if target.mark.is_some() {
                self.message = "Annotation unavailable · opened the original location".into();
            }
        }
        tracing::info!(work_citation_visits = 1, "Followed reading reference");
    }
}
