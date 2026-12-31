//! One read-only source per tab. Only the current section is mounted. A
//! chapter change replaces text, projection and annotation ranges together.
mod citation;
pub(crate) mod geometry;
mod notes;
mod paging;
mod search;
mod storage;

use super::*;
use anyhow::{Result, ensure};
pub(crate) use notes::Draft;
pub(crate) use storage::{
    Anchor, COMMENT_LIMIT, Change as NoteChange, MAX_BOXES, Note, Notes, Position,
};
use violet_document::book::{Book, Chapter};
use violet_editor::Highlight;

pub(crate) struct Reading {
    #[cfg(not(windows))]
    pub(crate) waiting_for_pdf: Option<Cancel>,
    pub pdf_view: Option<tex::PageView>,
    pub jump: Option<violet_reader::Passage>,
    pub search: search::Matches,
    index_bytes: usize,
    toc: Vec<(usize, usize)>,
    image: Option<(usize, geometry::Region)>,
    pub wheel: paging::Wheel,
    pub book: Option<Arc<Book>>,
    pub unit: usize,
    chapter: Option<Chapter>,
    name: String,
    pub progress: Position,
    pub notes: Arc<Notes>,
    pub focus: Option<usize>,
    pub damaged: bool,
    pub marks: Vec<Highlight>,
    pub saving: bool,
    pending: Option<(u64, usize, Cancel)>,
}

impl Drop for Reading {
    fn drop(&mut self) {
        #[cfg(not(windows))]
        if let Some(stop) = self.waiting_for_pdf.take() {
            stop.stop();
        }
        self.cancel();
    }
}

pub(crate) enum Update {
    Chapter {
        path: PathBuf,
        ticket: u64,
        unit: usize,
        destination: Destination,
        result: Result<Chapter, String>,
    },
    Saved {
        name: String,
        result: Result<Notes, String>,
        editor: bool,
    },
    Results(u64, Vec<commands::Choice>, bool),
}

#[derive(Default)]
pub(crate) struct Destination {
    pub restore: bool,
    pub at_end: bool,
    pub fragment: String,
    pub range: Range<usize>,
    pub offset: f32,
}

impl Reading {
    pub fn open(path: &Path) -> Result<(ws::Loaded, Box<Self>)> {
        ensure!(
            path.is_absolute() && !ws::remote(path) && path.is_file(),
            "Select a local book"
        );
        let book = if tex::is_pdf(path) {
            None
        } else {
            Some(Arc::new(Book::open(path)?))
        };
        let hash = match &book {
            Some(book) => book.id,
            None => storage::pdf_key(path)?,
        };
        let name = blake3::Hash::from(hash).to_hex().to_string();
        let mut progress = Position::load(&name);
        let chapter = if let Some(b) = &book {
            if progress.unit >= b.sections() {
                progress = Position::default();
            }
            Some(match b.chapter(progress.unit) {
                Ok(c) => c,
                Err(_) if progress.unit != 0 => {
                    progress = Position::default();
                    b.chapter(0)?
                }
                Err(e) => return Err(e),
            })
        } else {
            None
        };
        let notes = Notes::read(&name);
        let damaged = notes.is_err();
        let mut reader = Box::new(Self {
            #[cfg(not(windows))]
            waiting_for_pdf: None,
            pdf_view: None,
            jump: None,
            search: Default::default(),
            index_bytes: book.as_ref().map_or(0, |b| b.index_bytes()),
            toc: Vec::new(),
            image: None,
            wheel: Default::default(),
            book,
            chapter,
            unit: progress.unit,
            name,
            progress,
            saving: false,
            pending: None,
            notes: Arc::new(notes.unwrap_or_default()),
            focus: None,
            damaged,
            marks: Vec::new(),
        });
        reader.index_chapter();
        let rope = reader
            .chapter
            .as_ref()
            .map(|c| c.text.clone())
            .unwrap_or_default();
        let file = ws::Loaded {
            readonly: true,
            path: path.into(),
            hash,
            bom: false,
            paged: false,
            len: rope.len_bytes() as u64,
            rope,
            offset: 0,
        };
        Ok((file, reader))
    }
    pub fn attach(self: Box<Self>, doc: &mut FileDoc) {
        doc.analysis = Analysis::Plain;
        doc.schema = None;
        doc.parse = ParseState::Ready;
        if let Some(c) = &self.chapter {
            doc.doc = c.view.clone();
        }
        doc.cache_weight = doc.doc.cache_weight(doc.buffer.text().len_bytes()) + self.extra_bytes();
        doc.reading = Some(self);
    }
    fn cancel(&mut self) {
        if let Some((_, _, stop)) = self.pending.take() {
            stop.stop();
        }
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn extra_bytes(&self) -> usize {
        self.index_bytes
            + self.notes.bytes
            + self.marks.capacity() * size_of::<Highlight>()
            + self.toc.capacity() * size_of::<(usize, usize)>()
    }
    fn index_chapter(&mut self) {
        self.index_notes();
        self.toc.clear();
        let (Some(book), Some(chapter)) = (&self.book, &self.chapter) else {
            return;
        };
        let start = book.contents.partition_point(|e| e.section < self.unit);
        if start > 0 {
            self.toc.push((0, start - 1));
        }
        for (i, item) in book
            .contents
            .iter()
            .enumerate()
            .skip(start)
            .take_while(|(_, e)| e.section == self.unit)
        {
            self.toc
                .push((chapter.offset(&item.fragment).unwrap_or(item.offset), i));
        }
        self.toc.sort_unstable();
    }
    fn index_notes(&mut self) {
        self.image = None;
        self.marks.clear();
        let Some(chapter) = &self.chapter else { return };
        let mut through = 0;
        for note in self.notes.on(self.unit) {
            if let Anchor::Text(r) = &note.anchor
                && r.end <= chapter.text.len_bytes()
                && boundary(&chapter.text, r.start) == r.start
                && boundary(&chapter.text, r.end) == r.end
            {
                through = through.max(r.end);
                self.marks.push(Highlight {
                    range: r.clone(),
                    through,
                    color: note.tint(),
                    underline: !note.comment.is_empty(),
                });
            }
        }
    }
    pub fn current_toc(&self, byte: usize) -> Option<usize> {
        self.toc
            .partition_point(|(at, _)| *at <= byte)
            .checked_sub(1)
            .map(|i| self.toc[i].1)
    }
}

impl Violet {
    pub(crate) fn reading(&self) -> Option<&Reading> {
        self.docs
            .get(&self.panes.get(self.active)?.path)?
            .reading
            .as_deref()
    }
    pub(crate) fn book(&self) -> Option<&Book> {
        self.reading()?.book.as_deref()
    }
    pub(crate) fn save_reading_position(&self, path: &Path) {
        let Some(r) = self.docs.get(path).and_then(|d| d.reading.as_deref()) else {
            return;
        };
        let mut next = Position {
            unit: r.unit,
            ..Default::default()
        };
        if r.book.is_some() {
            if let Some(pane) = self
                .panes
                .get(self.active)
                .filter(|p| p.path == path)
                .or_else(|| self.panes.iter().find(|p| p.path == path))
            {
                next.byte = pane.view.anchor;
                next.offset = pane.view.offset;
            } else if let Some(p) = self.places.get(path) {
                next.byte = p.anchor;
                next.offset = p.offset;
            } else {
                return;
            }
        }
        if next != r.progress
            && let Err(e) = next.save(&r.name)
        {
            tracing::warn!(%e, "Cannot save reading position");
        }
    }
    pub(crate) fn reading_units(&self) -> Option<(&'static str, usize)> {
        let r = self.reading()?;
        match &r.book {
            Some(b) => Some((
                if b.format == "CBZ" { "Page" } else { "Chapter" },
                b.sections(),
            )),
            None => Some(("Page", self.pdf_pages()?)),
        }
    }

    pub(crate) fn goto_unit(&mut self, q: &str, w: &mut Window) {
        let Some((_, count)) = self.reading_units() else {
            return;
        };
        if let Ok(n) = q.trim().parse::<usize>()
            && (1..=count).contains(&n)
        {
            self.dismiss();
            self.docks.close_drawers();
            if self.book().is_some() {
                self.visit_chapter(n - 1, Destination::default())
            } else {
                self.visit_pdf_note(n, w)
            }
        } else if let Some(p) = &mut self.palette {
            p.note = "Enter a number in the range shown.".into();
            p.sel[0] = Selection {
                anchor: 0,
                head: q.len(),
            };
        }
    }

    pub(crate) fn select_book_toc(&mut self, index: usize) {
        let Some(entry) = self.book().and_then(|b| b.contents.get(index)) else {
            return;
        };
        let start = entry.offset;
        self.visit_chapter(
            entry.section,
            Destination {
                fragment: entry.fragment.clone(),
                range: start..start,
                ..Default::default()
            },
        );
    }
    pub(crate) fn turn_chapter(&mut self, next: bool) {
        let Some(r) = self.reading() else { return };
        let Some(book) = &r.book else { return };
        let current = r.pending.as_ref().map_or(r.unit, |(_, i, _)| *i);
        let unit = if next {
            current + 1
        } else {
            current.saturating_sub(1)
        };
        if unit == current || unit >= book.sections() {
            self.message = if next {
                "End of book"
            } else {
                "Beginning of book"
            }
            .into();
            return;
        }
        self.visit_chapter(unit, Destination::default());
    }
    pub(crate) fn follow_book_link(&mut self, href: &str) {
        if let Some((n, id)) = href.split_once(':')
            && let Ok(unit) = n.parse()
        {
            self.visit_chapter(
                unit,
                Destination {
                    fragment: id.into(),
                    ..Default::default()
                },
            );
        }
    }
    pub(crate) fn visit_chapter(&mut self, unit: usize, destination: Destination) {
        if self.panes.is_empty() {
            return;
        }
        let path = self.pane().path.clone();
        let Some(reader) = self.docs.get_mut(&path).and_then(|d| d.reading.as_mut()) else {
            return;
        };
        reader.cancel();
        let Some(source) = reader.book.clone().filter(|b| unit < b.sections()) else {
            return;
        };
        if reader.unit == unit {
            self.place_book(&path, destination);
            return;
        }
        self.serial += 1;
        let ticket = self.serial;
        let cancel = Cancel::default();
        reader.pending = Some((ticket, unit, cancel.clone()));
        if !self.jobs.submit(true, move |tx| {
            if cancel.stopped() {
                return;
            }
            let result = source.chapter(unit).map_err(|e| e.to_string());
            if !cancel.stopped() {
                let _ = tx.send_blocking(Event::Reading(Box::new(Update::Chapter {
                    path,
                    ticket,
                    unit,
                    destination,
                    result,
                })));
            }
        }) {
            reader.cancel();
            self.message = "File queue busy".into();
        }
    }
    fn place_book(&mut self, path: &Path, destination: Destination) {
        let doc = &self.docs[path];
        let Some(r) = &doc.reading else { return };
        let Some(c) = &r.chapter else { return };
        let t = &c.text;
        let at = if destination.fragment.is_empty() {
            boundary(t, destination.range.start)
        } else {
            c.offset(&destination.fragment).unwrap_or_default()
        };
        let end = boundary(t, destination.range.end).max(at);
        let line = t
            .byte_to_line(at)
            .saturating_sub(if at < end { 2 } else { 0 });
        for (i, p) in self
            .panes
            .iter_mut()
            .enumerate()
            .filter(|(_, p)| p.path == path)
        {
            if !destination.restore
                && i == self.active
                && (p.chapter != Some(r.unit) || p.view.top != line)
            {
                p.back.push(p.place());
                if p.back.len() > 200 {
                    p.back.remove(0);
                }
                p.forward.clear();
            }
            p.chapter = Some(r.unit);
            p.sel = vec![Selection::at(at)];
            p.highlight = (at < end).then_some(at..end);
            p.view.follow = false;
            p.view.top = if destination.at_end {
                let lines = (f32::from(p.view.bounds.size.height) / 32.) as usize;
                t.len_lines().saturating_sub(lines.saturating_sub(1).max(1))
            } else {
                line
            };
            p.view.anchor = t.line_to_byte(p.view.top);
            p.view.offset = destination.offset;
            p.view.x = 0.;
        }
    }
    pub(crate) fn reading_update(&mut self, update: Update) {
        match update {
            Update::Chapter {
                path,
                ticket,
                unit,
                destination,
                result,
            } => {
                let Some(doc) = self.docs.get_mut(&path) else {
                    return;
                };
                let Some(r) = doc.reading.as_mut() else {
                    return;
                };
                if !r.pending.as_ref().is_some_and(|p| p.0 == ticket) {
                    return;
                }
                r.pending = None;
                if !self.panes.iter().any(|p| p.path == path) {
                    return;
                }
                let chapter = match result {
                    Ok(chapter) => chapter,
                    Err(e) => {
                        self.message = e;
                        return;
                    }
                };
                doc.generation = ticket;
                doc.buffer = Buffer::new(chapter.text.clone());
                doc.lines = chapter.text.len_lines();
                doc.len = chapter.text.len_bytes() as u64;
                doc.doc = chapter.view.clone();
                r.chapter = Some(chapter);
                r.unit = unit;
                r.index_chapter();
                doc.cache_weight =
                    doc.doc.cache_weight(doc.buffer.text().len_bytes()) + r.extra_bytes();
                self.places.remove(&path);
                for p in self.panes.iter_mut().filter(|p| p.path == path) {
                    p.view.invalidate();
                }
                self.place_book(&path, destination);
                if self.pane().path == path {
                    self.message.clear();
                    self.find.invalidate();
                }
                self.trim_inactive();
            }
            Update::Saved {
                name,
                result,
                editor,
            } => self.notes_saved(&name, result, editor),
            Update::Results(id, items, limited) if id == self.search_id => {
                if let Some(p) = &mut self.palette {
                    p.items = items;
                    p.busy = false;
                    if limited {
                        p.note = "Limited results".into();
                    } else if p.items.is_empty() {
                        p.note = "No results".into();
                    }
                }
            }
            _ => {}
        }
    }
}
