//! Read-only spreadsheet and scientific array views. A job ticket follows
//! the file across split panes. Changing sheet invalidates stale search hits,
//! and a copy always goes to a separate recoverable, untitled document.
mod preview;
use super::*;
use violet_document::{
    data::Cell,
    sheets::{Sheet, Workbook},
};

struct Pending {
    index: usize,
    id: u64,
    stop: Cancel,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.stop.stop()
    }
}

pub(super) struct Mount {
    pub book: Arc<Workbook>,
    pub index: usize,
    pub view: Arc<Sheet>,
    original: Option<Arc<Sheet>>,
    pending: Option<Pending>,
    extra_names: Option<Vec<String>>,
}
pub(super) struct Update {
    path: PathBuf,
    ticket: u64,
    index: usize,
    filter: bool,
    result: Result<preview::Output, String>,
}

impl Mount {
    pub fn open(
        path: &Path,
        start: usize,
        stop: &Cancel,
    ) -> anyhow::Result<(ws::Loaded, Box<Self>)> {
        anyhow::ensure!(
            !ws::remote(path) && path.is_absolute(),
            "Choose a local workbook"
        );
        let book = Workbook::open(path, &|| stop.stopped())?;
        let index = if start < book.names.len() { start } else { 0 };
        let view = book.sheet(index, &|| stop.stopped())?;
        Ok(Self::from_sheet(path, book, index, view))
    }
    pub fn from_sheet(
        path: &Path,
        book: Workbook,
        index: usize,
        view: Sheet,
    ) -> (ws::Loaded, Box<Self>) {
        let f = ws::Loaded {
            path: path.to_owned(),
            rope: view.text.clone(),
            hash: [0; 32],
            readonly: true,
            bom: false,
            paged: false,
            offset: 0,
            len: book.len,
        };
        (
            f,
            Box::new(Self {
                book: Arc::new(book),
                index,
                view: Arc::new(view),
                original: None,
                pending: None,
                extra_names: None,
            }),
        )
    }
    pub fn attach(self: Box<Self>, d: &mut FileDoc) {
        d.schema = None;
        d.analysis = Analysis::Data(self.view.template);
        d.parse = ParseState::Ready;
        d.parsed = d.buffer.revision();
        d.doc = self.view.doc.clone();
        let overview = self.reader().is_some() && self.index == 0;
        let extra = self.extra_names.as_deref().map_or(0, |names| {
            names
                .iter()
                .map(|n| n.capacity() + size_of::<String>())
                .sum()
        });
        d.cache_weight = self.book.bytes()
            + extra
            + if overview && !self.filtered() {
                0
            } else {
                self.view.bytes()
            }
            + if overview {
                0
            } else {
                self.original.as_ref().map_or(0, |s| s.bytes())
            };
        d.workbook = Some(self);
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }
    pub fn filtered(&self) -> bool {
        self.original.is_some()
    }
    pub fn names(&self) -> &[String] {
        self.extra_names.as_deref().unwrap_or(&self.book.names)
    }
    pub fn choices(&self, query: &str) -> Vec<commands::Choice> {
        let term = query.trim().to_lowercase();
        let number = term.parse::<usize>().ok();
        self.names()
            .iter()
            .enumerate()
            .filter(|(i, name)| {
                term.is_empty() || number == Some(i + 1) || name.to_lowercase().contains(&term)
            })
            .map(|(i, _)| commands::Choice::Sheet(i))
            .collect()
    }
    pub fn label(&self) -> &str {
        &self.names()[self.index]
    }
    pub fn reader(&self) -> Option<&'static str> {
        match self.book.format {
            "XLS" => Some("xlrd"),
            "Parquet" | "Arrow" => Some("PyArrow"),
            _ => None,
        }
    }
}

pub fn address(cell: Cell) -> String {
    format!(
        "{}{}",
        violet_document::data::column_label(cell.col),
        cell.row + 1
    )
}

fn parse_address(s: &str) -> Option<Cell> {
    let n = s.bytes().take_while(u8::is_ascii_alphabetic).count();
    if !(1..=3).contains(&n) {
        return None;
    }
    let mut column = 0usize;
    for c in s[..n].bytes() {
        column = column * 26 + (c.to_ascii_uppercase() - b'A' + 1) as usize;
    }
    let row = s[n..].parse::<usize>().ok()?.checked_sub(1)?;
    Some(Cell {
        row,
        col: column - 1,
    })
}

impl Pane {
    pub(crate) fn rectangle(&self, active: Cell) -> Option<(Cell, Cell)> {
        let other = self.cell_anchor?;
        Some((
            Cell {
                row: active.row.min(other.row),
                col: active.col.min(other.col),
            },
            Cell {
                row: active.row.max(other.row),
                col: active.col.max(other.col),
            },
        ))
    }
}
impl Violet {
    pub(crate) fn extend_cells(&mut self, cell: Cell, extend: bool) {
        let corner = if extend {
            self.pane().cell_anchor.or_else(|| {
                self.current()
                    .model()
                    .map(|m| m.locate(self.pane().sel.last().unwrap().range().start))
            })
        } else {
            None
        };
        if self.select_cell(cell) {
            self.pane_mut().cell_anchor = corner.filter(|&c| c != cell);
        }
    }
    fn selected_cells(&self) -> Option<(Cell, Cell)> {
        let cell = self
            .current()
            .model()?
            .locate(self.pane().sel.last()?.range().start);
        self.pane().rectangle(cell)
    }
    pub(crate) fn copy_cells(&mut self, as_csv: bool) {
        let Some(m) = self.sheet() else { return };
        let Some(corners) = self.selected_cells() else {
            return;
        };
        let source = m.view.clone();
        let version = self.current().version();
        if !self.jobs.submit(true, move |out| {
            let result = source
                .rectangle(corners.0, corners.1, if as_csv { b',' } else { b'\t' })
                .map_err(|e| e.to_string());
            let _ = out.send_blocking(Event::CellCopy(version, corners, as_csv, result));
        }) {
            self.message = "File queue busy".into();
        }
    }
    pub(crate) fn cells_ready(
        &mut self,
        version: ws::review::Version,
        corners: (Cell, Cell),
        as_csv: bool,
        result: Result<Rope, String>,
        cx: &mut Context<Self>,
    ) {
        if self.sheet().is_none()
            || self.current().version() != version
            || self.selected_cells() != Some(corners)
            || self.dialog.is_some()
            || self.palette.is_some()
            || self.ime.is_some()
        {
            return;
        }
        match result {
            Err(e) => self.message = e,
            Ok(text) if as_csv => self.open_copy(version, "selection.csv", text, cx),
            Ok(text) => {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.to_string()));
                self.message = "Cells copied".into();
            }
        }
    }
    pub(crate) fn sheet(&self) -> Option<&Mount> {
        self.panes
            .get(self.active)
            .and_then(|p| self.docs.get(&p.path))?
            .workbook
            .as_deref()
    }
    pub(crate) fn goto_cell(&mut self, query: &str) {
        if let Some(cell) = parse_address(query.trim())
            && self.select_cell(cell)
        {
            self.dismiss();
        } else if let Some(p) = &mut self.palette {
            p.note = "Enter an existing cell, for example B2.".into();
            p.sel[0] = Selection {
                anchor: 0,
                head: query.len(),
            };
        }
    }
    pub(crate) fn sheet_command(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(m) = self.sheet() else { return };
        let index = m.pending.as_ref().map_or(m.index, |p| p.index);
        match id {
            "sheet-preview" if !m.busy() && m.reader().is_some() => {
                if m.extra_names.is_some() {
                    self.switch_sheet(usize::from(m.index == 0), None)
                } else {
                    self.open_dialog(Dialog::Preview(
                        self.current().version(),
                        m.reader().unwrap(),
                    ));
                }
            }
            "sheet-list" => self.palette(commands::Kind::Sheets, cx),
            "sheet-prev" if index > 0 => self.switch_sheet(index - 1, None),
            "sheet-next" if index + 1 < m.names().len() => self.switch_sheet(index + 1, None),
            "sheet-filter" if !m.busy() && m.filtered() => {
                let path = self.pane().path.clone();
                let mut m = self.docs.get_mut(&path).unwrap().workbook.take().unwrap();
                m.view = m.original.take().unwrap();
                self.replace_sheet(path, m);
            }
            "sheet-filter" if !m.busy() && m.view.rows != 0 => {
                let cell = self
                    .current()
                    .model()
                    .unwrap()
                    .locate(self.pane().sel.last().unwrap().range().start);
                if m.view.template.header && cell.row == 0 {
                    self.message = "Choose a data cell to filter".into();
                    return;
                }
                self.switch_sheet(index, Some(cell));
            }
            "sheet-copy" if !m.busy() && self.pane().cell_anchor.is_some() => self.copy_cells(true),
            "sheet-copy" if !m.busy() && m.view.rows != 0 => {
                let text = m.view.text.clone();
                self.open_copy(self.current().version(), "sheet.csv", text, cx);
            }
            _ if m.busy() => self.message = "Please wait…".into(),
            "sheet-filter" | "sheet-copy" => self.message = "The sheet is empty".into(),
            _ => (),
        }
    }
    pub(crate) fn switch_sheet(&mut self, index: usize, filter: Option<Cell>) {
        self.load_sheet(index, filter, false)
    }
    pub(crate) fn approve_preview(&mut self, version: ws::review::Version) {
        if self
            .sheet()
            .is_some_and(|m| m.reader().is_some() && m.extra_names.is_none() && !m.busy())
            && self.current().version() == version
        {
            self.load_sheet(1, None, true)
        }
    }
    fn load_sheet(&mut self, index: usize, filter: Option<Cell>, confirmed: bool) {
        self.dismiss();
        let Some(m) = self.sheet() else { return };
        if !confirmed && index >= m.names().len() {
            return;
        }
        let path = self.pane().path.clone();
        if index == m.index && filter.is_none() {
            self.docs
                .get_mut(&path)
                .unwrap()
                .workbook
                .as_mut()
                .unwrap()
                .pending = None;
            return;
        }
        let source = m.book.clone();
        let assisted = index > 0 && m.reader().is_some() && (confirmed || m.extra_names.is_some());
        let current = filter.map(|c| (c, m.view.clone()));
        let token = Cancel::default();
        let stop = token.clone();
        self.serial += 1;
        let ticket = self.serial;
        let key = path.clone();
        if !self.jobs.submit(!assisted, move |tx| {
            if stop.stopped() {
                return;
            }
            let cancel = || stop.stopped();
            let result = match current {
                Some((cell, view)) => view
                    .matching_rows(cell, &cancel)
                    .map(|v| (Arc::new(v), None)),
                None if assisted => preview::load(&key, &source, index, &stop),
                None => source.sheet(index, &cancel).map(|v| (Arc::new(v), None)),
            }
            .map_err(|e| e.to_string());
            if !stop.stopped() {
                let _ = tx.send_blocking(Event::Sheet(Update {
                    path: key,
                    ticket,
                    index,
                    filter: filter.is_some(),
                    result,
                }));
            }
        }) {
            self.message = "File queue busy".into();
            return;
        }
        self.docs
            .get_mut(&path)
            .unwrap()
            .workbook
            .as_mut()
            .unwrap()
            .pending = Some(Pending {
            index,
            id: ticket,
            stop: token,
        });
        self.message.clear();
    }
    pub(crate) fn sheet_ready(&mut self, update: Update) {
        let Some(doc) = self.docs.get_mut(&update.path) else {
            return;
        };
        let Some(m) = &mut doc.workbook else { return };
        if !m.pending.as_ref().is_some_and(|p| p.id == update.ticket) {
            return;
        }
        m.pending = None;
        let (view, names) = match update.result {
            Ok(v) => v,
            Err(message) => {
                if self
                    .panes
                    .get(self.active)
                    .is_some_and(|p| p.path == update.path)
                {
                    self.message = message
                }
                return;
            }
        };
        let mut m = doc.workbook.take().unwrap();
        if let Some(names) = names {
            m.extra_names = Some(names)
        }
        m.original = update.filter.then(|| m.view.clone());
        m.index = update.index;
        m.view = view;
        self.replace_sheet(update.path, m);
    }

    fn replace_sheet(&mut self, path: PathBuf, mount: Box<Mount>) {
        let doc = self.docs.get_mut(&path).unwrap();
        self.serial += 1;
        doc.generation = self.serial;
        doc.lines = mount.view.text.len_lines();
        doc.buffer = Buffer::new(mount.view.text.clone());
        for p in self.panes.iter_mut().filter(|p| p.path == path) {
            p.mode = Mode::Live;
            p.sel = vec![Selection::at(0)];
            p.highlight = None;
            p.chapter = Some(mount.index);
            p.cell_anchor = None;
            p.view.invalidate();
            p.view.jump(0);
            p.view.follow = true;
        }
        mount.attach(doc);
        self.places.remove(&path);
        if self.panes.get(self.active).is_some_and(|p| p.path == path) {
            self.find.invalidate();
            self.message.clear();
        }
        self.trim_inactive();
    }
}

#[test]
fn worksheet_coordinates_are_one_based_and_checked() {
    for col in [0, 25, 26, 51, 52, 702, 1023] {
        let c = Cell { row: 100, col };
        assert_eq!(parse_address(&address(c)), Some(c));
    }
    assert_eq!(parse_address("z7"), Some(Cell { row: 6, col: 25 }));
    for input in [
        "0",
        "A0",
        "Z",
        "你1",
        "A-1",
        "FFFF2",
        "a999999999999999999999999",
    ] {
        assert_eq!(parse_address(input), None)
    }
}
