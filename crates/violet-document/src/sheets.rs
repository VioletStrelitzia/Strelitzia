//! Workbook mounts are read-only. One sheet at a time is projected onto
//! the existing indexed CSV view, never onto a dense rectangle of cell objects.
//! Readers do not invoke macros, formula engines, Python, or the network.
mod numpy;
mod office;
mod parquet;
#[cfg(test)]
mod tests;

use crate::{
    Document,
    archive::Archive,
    data::{Cell, Format, Model, Template},
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
    sync::{Arc, Mutex},
};
use violet_core::{Rope, RopeBuilder};

const MAX_ROWS: usize = 100_000;
const MAX_COLUMNS: usize = 1024;
const MAX_CELLS: usize = 1_000_000;
const MAX_BYTES: usize = 12 << 20;
const MAX_SHEETS: usize = 2048;
const MAX_VALUE: usize = 512 << 10;
const MAX_FORMULAS: usize = 8192;
const BAD: &str = "Invalid workbook";
const LIMIT: &str = "Workbook index exceeds the limit";

pub fn supported(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        [
            "xlsx", "xlsm", "xltx", "xltm", "ods", "npy", "npz", "parquet", "pq", "xls", "feather",
            "arrow",
        ]
        .iter()
        .any(|s| e.eq_ignore_ascii_case(s))
    })
}

enum Source {
    Office(office::Office),
    Npy(Mutex<File>),
    Npz(Archive, Vec<usize>),
    Overview(Box<Sheet>),
}

pub struct Workbook {
    pub names: Vec<String>,
    pub format: &'static str,
    pub len: u64,
    source: Source,
}
impl Workbook {
    pub fn open(path: &Path, cancel: &dyn Fn() -> bool) -> Result<Self> {
        ensure!(
            path.is_absolute() && path.is_file(),
            "Choose a local workbook"
        );
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        ensure!(meta.is_file(), "Choose a local workbook");
        let len = meta.len();
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let (source, names, format) = match ext.as_str() {
            "parquet" | "pq" => {
                let schema = parquet::schema(file, len, cancel)?;
                (
                    Source::Overview(Box::new(schema)),
                    vec!["Schema".into()],
                    "Parquet",
                )
            }
            "xls" | "feather" | "arrow" => {
                let mut sig = [0; 8];
                file.read_exact(&mut sig).context(BAD)?;
                let (format, tool) = if ext == "xls" {
                    ensure!(
                        sig == [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1],
                        "Expected an Excel 97–2003 workbook"
                    );
                    ("XLS", "xlrd")
                } else {
                    ensure!(
                        &sig[..6] == b"ARROW1",
                        "Expected a Feather V2 or Arrow IPC file"
                    );
                    ("Arrow", "PyArrow")
                };
                let mut grid = Grid {
                    header: true,
                    ..Grid::default()
                };
                for (key, text) in [
                    ("File", "Value"),
                    ("Format", format),
                    ("Bytes", &len.to_string()),
                    ("Preview", "Python 3"),
                    ("Library", tool),
                ] {
                    grid.push(0, key)?;
                    grid.push(1, text)?;
                    grid.commit();
                }
                (
                    Source::Overview(Box::new(grid.finish(String::new(), cancel)?)),
                    vec!["Overview".into()],
                    format,
                )
            }
            "npy" => (
                Source::Npy(Mutex::new(file)),
                vec![
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ],
                "NumPy",
            ),
            "npz" => {
                let zip = Archive::open(file).context(BAD)?;
                let mut names = Vec::new();
                let mut members = Vec::new();
                for (i, name) in zip.names() {
                    if let Some(label) = name.strip_suffix(".npy") {
                        ensure!(members.len() < MAX_SHEETS, LIMIT);
                        names.push(label.to_owned());
                        members.push(i);
                    }
                }
                (Source::Npz(zip, members), names, "NPZ")
            }
            "xlsx" | "xlsm" | "xltx" | "xltm" | "ods" => {
                let mut sig = [0u8; 8];
                file.read_exact(&mut sig).context(BAD)?;
                ensure!(
                    sig != [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1],
                    "Encrypted or legacy workbook. Open an unprotected XLSX copy."
                );
                let ods = ext == "ods";
                let (office, names) =
                    office::Office::open(Archive::open(file).context(BAD)?, ods, cancel)?;
                (
                    Source::Office(office),
                    names,
                    if ods { "ODS" } else { "Excel" },
                )
            }
            _ => bail!("Unsupported workbook format"),
        };
        ensure!(!names.is_empty(), "No readable sheets or arrays");
        Ok(Self {
            names,
            format,
            len,
            source,
        })
    }
    pub fn bytes(&self) -> usize {
        let labels = self.names.capacity() * size_of::<String>()
            + self.names.iter().map(String::capacity).sum::<usize>();
        labels
            + size_of::<Self>()
            + match &self.source {
                Source::Office(s) => s.bytes(),
                Source::Npy(_) => 0,
                Source::Overview(s) => s.bytes(),
                Source::Npz(z, m) => z.storage_bytes() + m.capacity() * size_of::<usize>(),
            }
    }
    pub fn sheet(&self, index: usize, cancel: &dyn Fn() -> bool) -> Result<Sheet> {
        ensure!(index < self.names.len(), BAD);
        ensure!(!cancel(), "Cancelled");
        match &self.source {
            Source::Overview(s) => Ok(s.as_ref().clone()),
            Source::Office(source) => source.read(index, cancel),
            Source::Npy(file) => numpy::file(file, self.len, cancel),
            Source::Npz(archive, members) => {
                archive.stream(members[index], u32::MAX as u64, |input, len| {
                    numpy::read(BufReader::new(input), len, cancel)
                })
            }
        }
    }
}

#[derive(Clone)]
pub struct Sheet {
    pub text: Rope,
    pub doc: Arc<Document>,
    pub template: Template,
    pub rows: usize,
    pub columns: usize,
    pub partial: bool,
    pub detail: String,
    pub formulas: usize,
    expressions: Vec<(Cell, Box<str>)>,
}
impl Sheet {
    /// Accept only bounded plain records from the explicitly requested
    /// local helper. None of its output is treated as a command or path.
    pub fn preview(
        csv: &str,
        header: bool,
        partial: bool,
        detail: String,
        stop: &dyn Fn() -> bool,
    ) -> Result<Self> {
        ensure!(csv.len() <= MAX_BYTES && !stop(), LIMIT);
        let text = Rope::from_str(if csv.is_empty() { "\"\"" } else { csv });
        let template = Template {
            format: Format::Delimited(b','),
            header,
            open_as_data: true,
        };
        let doc = Document::for_template(template, &text, None, true, stop);
        let Model::Grid(grid) = &doc.snapshot().context(BAD)?.model else {
            bail!(BAD)
        };
        ensure!(
            grid.rows() <= MAX_ROWS && grid.columns() <= MAX_COLUMNS,
            LIMIT
        );
        let rows = if csv.is_empty() { 0 } else { grid.rows() };
        let columns = grid.columns();
        Ok(Self {
            text,
            doc: Arc::new(doc),
            template,
            rows,
            columns,
            partial,
            detail,
            formulas: 0,
            expressions: Vec::new(),
        })
    }
    pub fn bytes(&self) -> usize {
        self.doc.cache_weight(self.text.len_bytes())
            + self.expressions.capacity() * size_of::<(Cell, Box<str>)>()
            + self.expressions.iter().map(|(_, s)| s.len()).sum::<usize>()
    }
    pub fn formula(&self, cell: Cell) -> Option<&str> {
        let ix = self
            .expressions
            .binary_search_by_key(&(cell.row, cell.col), |(c, _)| (c.row, c.col))
            .ok()?;
        Some(&self.expressions[ix].1)
    }
    pub fn rectangle(&self, start: Cell, end: Cell, separator: u8) -> Result<Rope> {
        let limit = "Selected cells exceed the copy limit";
        ensure!(
            start.row <= end.row
                && start.col <= end.col
                && end.row < self.rows
                && end.col < self.columns,
            BAD
        );
        ensure!(
            (end.row - start.row + 1).saturating_mul(end.col - start.col + 1) <= MAX_CELLS,
            limit
        );
        let model = &self.doc.snapshot().context(BAD)?.model;
        let mut out = RopeBuilder::new();
        let mut bytes = 0;
        let mut line = String::new();
        for row in start.row..=end.row {
            line.clear();
            if row != start.row {
                line.push('\n')
            }
            for col in start.col..=end.col {
                if col != start.col {
                    line.push(char::from(separator))
                }
                let value = model
                    .value(&self.text, Cell { row, col })
                    .unwrap_or_default();
                if value.contains(['"', '\r', '\n', char::from(separator)])
                    || (separator == b',' && value.is_empty() && col == start.col)
                {
                    line.push_str(&crate::data::encode(&value, separator, true))
                } else {
                    line.push_str(&value)
                }
                ensure!(bytes + line.len() <= MAX_BYTES, limit);
            }
            bytes += line.len();
            out.append(&line);
        }
        Ok(out.finish())
    }
    pub fn matching_rows(&self, cell: Cell, cancel: &dyn Fn() -> bool) -> Result<Sheet> {
        let model = &self.doc.snapshot().context(BAD)?.model;
        let Model::Grid(table) = model else {
            bail!(BAD)
        };
        let value = model.value(&self.text, cell).context(BAD)?;
        let mut output = Grid {
            header: self.template.header,
            partial: self.partial,
            ..Grid::default()
        };
        for row in 0..self.rows {
            if row % 128 == 0 {
                ensure!(!cancel(), "Cancelled")
            }
            if !(row == 0 && output.header)
                && !model
                    .value(&self.text, Cell { row, col: cell.col })
                    .is_some_and(|v| v == value)
            {
                continue;
            }
            let start = table.range(Cell { row, col: 0 }).context(BAD)?.start;
            let width = table.width(row);
            let end = table
                .range(Cell {
                    row,
                    col: width - 1,
                })
                .context(BAD)?
                .end;
            let first = self.expressions.partition_point(|(c, _)| c.row < row);
            for (c, s) in self
                .expressions
                .iter()
                .skip(first)
                .take_while(|(c, _)| c.row == row)
            {
                output.formula(c.col, s);
            }
            output.line = self.text.byte_slice(start..end).to_string();
            output.col = width;
            output.commit();
        }
        output.finish(self.detail.clone(), cancel)
    }
}

#[derive(Default)]
struct Grid {
    builder: RopeBuilder,
    line: String,
    row: usize,
    col: usize,
    width: usize,
    fields: usize,
    bytes: usize,
    header: bool,
    partial: bool,
    formulas: usize,
    expression_bytes: usize,
    expressions: Vec<(Cell, Box<str>)>,
}
impl Grid {
    fn formula(&mut self, col: usize, expr: &str) {
        self.formulas += 1;
        if self.expressions.len() < MAX_FORMULAS && self.expression_bytes + expr.len() <= MAX_VALUE
        {
            self.expression_bytes += expr.len();
            self.expressions
                .push((Cell { row: self.row, col }, expr.into()));
        }
    }
    /// Append complete rows only. Large coordinates never preallocate cells.
    fn push(&mut self, col: usize, value: &str) -> Result<bool> {
        ensure!(self.col <= col, BAD);
        if col >= MAX_COLUMNS
            || self.fields + col + 1 > MAX_CELLS
            || self.row >= MAX_ROWS
            || value.len() > MAX_VALUE
            || self.bytes + self.line.len() + value.len() + 1 >= MAX_BYTES
        {
            self.partial = true;
            return Ok(false);
        }
        for _ in self.col.saturating_sub(1)..col {
            self.line.push(',')
        }
        if value.contains([',', '\r', '\n', '"']) || value.is_empty() && col == 0 {
            self.line.push('"');
            for part in value.split_inclusive('"') {
                self.line.push_str(part);
                if part.ends_with('"') {
                    self.line.push('"')
                }
            }
            self.line.push('"');
        } else {
            self.line.push_str(value)
        }
        self.col = col + 1;
        Ok(true)
    }
    fn commit(&mut self) -> bool {
        if self.row >= MAX_ROWS
            || self.fields + self.col.max(1) > MAX_CELLS
            || self.bytes + self.line.len() + 3 > MAX_BYTES
        {
            self.partial = true;
            return false;
        }
        if self.row > 0 {
            self.builder.append("\n");
            self.bytes += 1;
        }
        let s = if self.line.is_empty() {
            "\"\""
        } else {
            &self.line
        };
        self.builder.append(s);
        self.bytes += s.len();
        self.width = self.width.max(self.col.max(1));
        self.fields += self.col.max(1);
        self.row += 1;
        self.col = 0;
        self.line.clear();
        true
    }
    fn advance(&mut self, row: usize, stop: &dyn Fn() -> bool) -> Result<bool> {
        ensure!(row >= self.row, BAD);
        if row >= MAX_ROWS {
            self.partial = true;
            return Ok(false);
        }
        while self.row < row {
            if self.row.is_multiple_of(256) {
                ensure!(!stop(), "Cancelled")
            }
            if !self.commit() {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn finish(mut self, detail: String, cancel: &dyn Fn() -> bool) -> Result<Sheet> {
        ensure!(!cancel(), "Cancelled");
        ensure!(
            self.row != 0 || !self.partial,
            "First row exceeds preview limits"
        );
        let text = if self.row == 0 {
            Rope::from_str("\"\"")
        } else {
            self.builder.finish()
        };
        let template = Template {
            format: Format::Delimited(b','),
            header: self.header,
            open_as_data: true,
        };
        let doc = Document::for_template(template, &text, None, true, cancel);
        ensure!(doc.snapshot().is_some(), "Table preview unavailable");
        self.expressions.retain(|(c, _)| c.row < self.row);
        Ok(Sheet {
            text,
            doc: Arc::new(doc),
            template,
            rows: self.row,
            columns: self.width,
            partial: self.partial,
            detail,
            formulas: self.formulas,
            expressions: self.expressions,
        })
    }
}
