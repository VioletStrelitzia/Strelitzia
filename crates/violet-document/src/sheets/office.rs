//! Small relationship files are parsed once. Cell XML is streamed;
//! dimensions, repeats and row numbers are never allocation sizes.
use super::*;
use crate::archive::resolve;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::{borrow::Cow, collections::HashMap};
mod ods;
mod serial;
mod values;

const MAX_XML: u64 = 96 << 20;
const META: u64 = 2 << 20;

pub(super) struct Office {
    zip: Archive,
    members: Vec<usize>,
    ods: bool,
    strings: Pool,
    styles: values::Styles,
}
#[derive(Default)]
struct Pool {
    bytes: String,
    ends: Vec<u32>,
}
impl Pool {
    fn get(&self, i: usize) -> Result<&str> {
        let end = *self.ends.get(i).context(BAD)? as usize;
        let start = if i == 0 { 0 } else { self.ends[i - 1] as usize };
        self.bytes.get(start..end).context(BAD)
    }
}

fn attribute(s: &BytesStart<'_>, key: &[u8]) -> Result<Option<String>> {
    for a in s.attributes().with_checks(false).take(96) {
        let pair = a.context(BAD)?;
        if pair.key.local_name().as_ref() == key {
            let value = std::str::from_utf8(&pair.value).context(BAD)?;
            ensure!(value.len() <= MAX_VALUE, LIMIT);
            return Ok(Some(
                quick_xml::escape::unescape(value)
                    .context(BAD)?
                    .into_owned(),
            ));
        }
    }
    Ok(None)
}
fn number(s: &BytesStart<'_>, key: &[u8], default: usize) -> Result<usize> {
    match attribute(s, key)? {
        Some(n) => n.parse().context(BAD),
        None => Ok(default),
    }
}
enum Step<'a> {
    Start(&'a BytesStart<'a>),
    End,
    Text(Cow<'a, str>),
}
fn walk(
    zip: &Archive,
    i: usize,
    cancel: &dyn Fn() -> bool,
    visit: &mut dyn FnMut(&[u8], Step<'_>) -> Result<bool>,
) -> Result<()> {
    zip.stream(i, MAX_XML, |stream, _| {
        // Cap a single malformed XML token before it can grow the scratch buffer.
        let mut rd = Reader::from_reader(BufReader::with_capacity(32 << 10, stream).take(0));
        rd.config_mut().expand_empty_elements = true;
        let mut buf = Vec::with_capacity(1024);
        let mut depth = 0usize;
        for n in 0..10_000_000 {
            if n % 1024 == 0 {
                ensure!(!cancel(), "Cancelled")
            }
            buf.clear();
            rd.get_mut().set_limit((MAX_VALUE + 512) as u64);
            let ev = rd.read_event_into(&mut buf).context(BAD)?;
            ensure!(ev.len() <= MAX_VALUE, LIMIT);
            let more = match &ev {
                Event::Start(s) => {
                    depth += 1;
                    ensure!(depth <= 96, LIMIT);
                    visit(s.local_name().as_ref(), Step::Start(s))?
                }
                Event::End(e) => {
                    depth = depth.checked_sub(1).context(BAD)?;
                    visit(e.local_name().as_ref(), Step::End)?
                }
                Event::Text(t) => visit(b"", Step::Text(t.decode().context(BAD)?))?,
                Event::CData(t) => visit(b"", Step::Text(t.decode().context(BAD)?))?,
                Event::GeneralRef(r) => {
                    let value = if let Some(c) = r.resolve_char_ref().context(BAD)? {
                        Cow::Owned(c.to_string())
                    } else {
                        Cow::Borrowed(
                            quick_xml::escape::resolve_predefined_entity(&r.decode().context(BAD)?)
                                .context(BAD)?,
                        )
                    };
                    visit(b"", Step::Text(value))?
                }
                Event::DocType(_) => bail!(BAD),
                Event::Eof => {
                    ensure!(depth == 0, BAD);
                    return Ok(());
                }
                _ => true,
            };
            if !more {
                return Ok(());
            }
        }
        bail!(LIMIT)
    })
    .context(if cancel() {
        "Cancelled"
    } else {
        "Cannot read workbook XML"
    })
}

fn string_table(zip: &Archive, cancel: &dyn Fn() -> bool) -> Result<Pool> {
    let mut pool = Pool::default();
    let Some(i) = zip.index("xl/sharedStrings.xml") else {
        return Ok(pool);
    };
    let mut take = false;
    let mut phonetic = false;
    let mut in_item = false;
    walk(zip, i, cancel, &mut |tag, step| {
        match (tag, step) {
            (b"si", Step::Start(_)) => in_item = true,
            (b"rPh", Step::Start(_)) => phonetic = true,
            (b"rPh", Step::End) => phonetic = false,
            (b"t", Step::Start(_)) => take = in_item && !phonetic,
            (b"t", Step::End) => take = false,
            (b"si", Step::End) => {
                ensure!(pool.ends.len() < MAX_CELLS, LIMIT);
                pool.ends.push(pool.bytes.len() as u32);
                in_item = false;
            }
            (_, Step::Text(t)) if take => {
                ensure!(pool.bytes.len() + t.len() <= MAX_BYTES, LIMIT);
                pool.bytes.push_str(&t);
            }
            _ => (),
        }
        Ok(true)
    })?;
    Ok(pool)
}

fn xml(raw: &[u8]) -> Result<roxmltree::Document<'_>> {
    roxmltree::Document::parse_with_options(
        std::str::from_utf8(raw).context(BAD)?,
        roxmltree::ParsingOptions {
            nodes_limit: 80_000,
            ..Default::default()
        },
    )
    .context(BAD)
}

impl Office {
    pub(super) fn open(
        zip: Archive,
        ods: bool,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(Self, Vec<String>)> {
        let mut members = Vec::new();
        let mut names = Vec::new();
        if ods {
            let id = zip.index("content.xml").context(BAD)?;
            ods::names(&zip, id, &mut names, cancel)?;
            return Ok((
                Self {
                    zip,
                    ods,
                    members: vec![id],
                    strings: Pool::default(),
                    styles: Default::default(),
                },
                names,
            ));
        }
        let wb = "xl/workbook.xml";
        let rel = zip.read(zip.index("xl/_rels/workbook.xml.rels").context(BAD)?, META)?;
        let book = zip.read(zip.index(wb).context(BAD)?, META)?;
        let relationships = xml(&rel)?;
        let doc = xml(&book)?;
        let mut pages = HashMap::new();
        for n in relationships
            .descendants()
            .filter(|n| n.has_tag_name("Relationship"))
        {
            let (Some(id), Some(target)) = (n.attribute("Id"), n.attribute("Target")) else {
                continue;
            };
            if n.attribute("TargetMode") == Some("External")
                || !n
                    .attribute("Type")
                    .is_some_and(|t| t.ends_with("/worksheet"))
            {
                continue;
            }
            let name = target
                .strip_prefix('/')
                .map(str::to_owned)
                .or_else(|| resolve(wb, target));
            if let Some(ix) = name.as_deref().and_then(|name| zip.index(name)) {
                ensure!(pages.insert(id, ix).is_none(), BAD);
            }
        }
        for n in doc.descendants().filter(|n| n.has_tag_name("sheet")) {
            let Some(id) = n.attributes().find(|a| a.name() == "id").map(|a| a.value()) else {
                continue;
            };
            if let Some(&ix) = pages.get(id) {
                ensure!(members.len() < MAX_SHEETS, LIMIT);
                let label = n.attribute("name").context(BAD)?;
                ensure!(label.len() <= 1024, LIMIT);
                names.push(label.to_owned());
                members.push(ix);
            }
        }
        let epoch = doc.descendants().any(|n| {
            n.has_tag_name("workbookPr") && matches!(n.attribute("date1904"), Some("true" | "1"))
        });
        let styles = values::Styles::load(&zip, epoch)?;
        let strings = string_table(&zip, cancel)?;
        Ok((
            Self {
                zip,
                ods,
                members,
                strings,
                styles,
            },
            names,
        ))
    }
    pub(super) fn bytes(&self) -> usize {
        self.zip.storage_bytes()
            + self.members.capacity() * size_of::<usize>()
            + self.strings.bytes.capacity()
            + self.strings.ends.capacity() * 4
            + self.styles.bytes()
    }
    pub(super) fn read(&self, index: usize, cancel: &dyn Fn() -> bool) -> Result<Sheet> {
        if self.ods {
            return ods::read(&self.zip, self.members[0], index, cancel);
        }
        let mut grid = Grid::default();
        let mut row = 0;
        let mut next = 0;
        let mut column = 0;
        let mut style = 0;
        let mut ty = None;
        let mut raw = String::new();
        let mut formula = String::new();
        let mut field = None;
        let mut in_cell = false;
        let mut in_table = false;
        let mut in_row = false;
        let mut phonetic = false;
        walk(&self.zip, self.members[index], cancel, &mut |tag, step| {
            match (tag, step) {
                (b"sheetData", Step::Start(_)) => in_table = true,
                (b"sheetData", Step::End) => in_table = false,
                (b"row", Step::Start(s)) if in_table => {
                    ensure!(!in_row, BAD);
                    row = number(s, b"r", row + 1)?.checked_sub(1).context(BAD)?;
                    ensure!(row < 1_048_576, BAD);
                    in_row = true;
                    next = 0;
                }
                (b"c", Step::Start(s)) if in_row => {
                    ensure!(!in_cell, BAD);
                    in_cell = true;
                    ty = attribute(s, b"t")?;
                    column = match attribute(s, b"r")? {
                        Some(r) => column_index(&r)?,
                        None => next,
                    };
                    style = number(s, b"s", 0)?;
                    next = column + 1;
                    raw.clear();
                    formula.clear();
                }
                (b"rPh", Step::Start(_)) => phonetic = true,
                (b"rPh", Step::End) => phonetic = false,
                (b"v" | b"t" | b"f", Step::Start(_)) if in_cell && !phonetic => {
                    field = Some(tag[0])
                }
                (b"v" | b"t" | b"f", Step::End) => field = None,
                (_, Step::Text(t)) if field.is_some() => {
                    let value = if field == Some(b'f') {
                        &mut formula
                    } else {
                        &mut raw
                    };
                    ensure!(value.len() + t.len() <= MAX_VALUE, LIMIT);
                    value.push_str(&t)
                }
                (b"c", Step::End) if in_cell => {
                    in_cell = false;
                    field = None;
                    if raw.is_empty() && formula.is_empty() {
                        return Ok(true);
                    }
                    if !grid.advance(row, cancel)? {
                        return Ok(false);
                    }
                    if !formula.is_empty() {
                        grid.formula(column, &formula)
                    }
                    let value = match ty.as_deref() {
                        _ if raw.is_empty() && !formula.is_empty() => {
                            Cow::Owned(format!("={formula}"))
                        }
                        Some("s") => Cow::Borrowed(self.strings.get(raw.parse().context(BAD)?)?),
                        Some("b") => Cow::Borrowed(if raw == "1" || raw == "true" {
                            "TRUE"
                        } else {
                            "FALSE"
                        }),
                        Some("n") | None => {
                            return grid
                                .push(column, self.styles.format(style, &raw, &mut [0; 19]));
                        }
                        _ => Cow::Borrowed(raw.as_str()),
                    };
                    return grid.push(column, &value);
                }
                (b"row", Step::End) if in_row => {
                    in_row = false;
                    row += 1;
                    if grid.col != 0 {
                        return Ok(grid.commit());
                    }
                }
                _ => (),
            }
            Ok(true)
        })?;
        grid.finish(String::new(), cancel)
    }
}

fn column_index(id: &str) -> Result<usize> {
    let mut column = 0usize;
    for c in id.bytes().take_while(u8::is_ascii_alphabetic) {
        column = column * 26 + usize::from(c.to_ascii_uppercase() - b'A' + 1);
        ensure!(column <= 16384, BAD);
    }
    column.checked_sub(1).context(BAD)
}
