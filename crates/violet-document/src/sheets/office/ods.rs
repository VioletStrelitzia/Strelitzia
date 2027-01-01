//! Repeats on trailing empty rows and columns in LibreOffice can span
//! the entire worksheet. Defer them until an actual value needs their gap.
use super::*;

pub(super) fn names(
    zip: &Archive,
    id: usize,
    names: &mut Vec<String>,
    cancel: &dyn Fn() -> bool,
) -> Result<()> {
    let mut depth = 0usize;
    walk(zip, id, cancel, &mut |tag, step| {
        match (tag, step) {
            (b"table", Step::Start(s)) => {
                depth += 1;
                if depth == 1 {
                    ensure!(names.len() < MAX_SHEETS, LIMIT);
                    let name = attribute(s, b"name")?.context(BAD)?;
                    ensure!(name.len() < 1024, LIMIT);
                    names.push(name);
                }
            }
            (b"table", Step::End) => depth = depth.checked_sub(1).context(BAD)?,
            _ => (),
        }
        Ok(true)
    })
}

pub(super) fn read(
    zip: &Archive,
    id: usize,
    index: usize,
    cancel: &dyn Fn() -> bool,
) -> Result<Sheet> {
    let mut grid = Grid::default();
    let mut table = 0;
    let mut depth = 0usize;
    let (mut row, mut col) = (0usize, 0usize);
    let (mut rows, mut cols) = (1, 1);
    let (mut value, mut text, mut expr) = (String::new(), String::new(), None::<String>);
    let mut in_cell = false;
    let mut in_text = false;
    let mut row_open = false;
    let mut annotation = false;
    walk(zip, id, cancel, &mut |tag, step| {
        match (tag, step) {
            (b"table", Step::Start(_)) => depth += 1,
            (b"table", Step::End) => {
                depth = depth.checked_sub(1).context(BAD)?;
                if depth == 0 {
                    if table == index {
                        return Ok(false);
                    }
                    table += 1;
                }
            }
            _ if depth != 1 || table != index => (),
            (b"table-row", Step::Start(s)) => {
                ensure!(!row_open, BAD);
                row_open = true;
                rows = number(s, b"number-rows-repeated", 1)?;
                ensure!(rows > 0, BAD);
                col = 0;
            }
            (b"table-cell" | b"covered-table-cell", Step::Start(s)) if row_open => {
                ensure!(!in_cell, BAD);
                in_cell = true;
                cols = number(s, b"number-columns-repeated", 1)?;
                ensure!(cols > 0, BAD);
                text.clear();
                value.clear();
                for key in [
                    "date-value",
                    "time-value",
                    "boolean-value",
                    "value",
                    "string-value",
                ] {
                    if let Some(v) = attribute(s, key.as_bytes())? {
                        value = v;
                        break;
                    }
                }
                expr = attribute(s, b"formula")?;
                in_text = false;
            }
            (b"annotation", Step::Start(_)) => annotation = true,
            (b"annotation", Step::End) => annotation = false,
            _ if annotation => (),
            (b"p", Step::Start(_)) if in_cell => {
                if !text.is_empty() {
                    text.push('\n')
                }
                in_text = true;
            }
            (b"p", Step::End) => in_text = false,
            (b"tab", Step::Start(_)) if in_text => text.push('\t'),
            (b"line-break", Step::Start(_)) if in_text => text.push('\n'),
            (b"s", Step::Start(s)) if in_text => {
                let count = number(s, b"c", 1)?;
                ensure!(count <= MAX_VALUE.saturating_sub(text.len()), LIMIT);
                text.extend(std::iter::repeat_n(' ', count));
            }
            (_, Step::Text(t)) if in_text => text.push_str(&t),
            (b"table-cell" | b"covered-table-cell", Step::End) if in_cell => {
                in_cell = false;
                in_text = false;
                let end = col.checked_add(cols).context(BAD)?;
                if value.is_empty() {
                    value = std::mem::take(&mut text)
                }
                if !value.is_empty() || expr.is_some() {
                    if !grid.advance(row, cancel)? {
                        return Ok(false);
                    }
                    for c in col..end {
                        if let Some(f) = &expr {
                            let f = f.trim_start_matches("of:=").trim_start_matches('=');
                            grid.formula(c, f);
                            if value.is_empty() {
                                value = format!("={f}")
                            }
                        }
                        if !grid.push(c, &value)? {
                            return Ok(false);
                        }
                    }
                }
                col = end;
            }
            (b"table-row", Step::End) if row_open => {
                row_open = false;
                if grid.col != 0 {
                    let line = (rows > 1).then(|| (grid.line.clone(), grid.col));
                    if !grid.commit() {
                        return Ok(false);
                    }
                    if let Some((raw, n)) = line {
                        for i in 1..rows {
                            if i % 128 == 0 {
                                ensure!(!cancel(), "Cancelled")
                            }
                            grid.line.clone_from(&raw);
                            grid.col = n;
                            if !grid.commit() {
                                return Ok(false);
                            }
                        }
                    }
                }
                row = row.checked_add(rows).context(BAD)?;
            }
            _ => (),
        }
        ensure!(text.len() <= MAX_VALUE, LIMIT);
        Ok(true)
    })?;
    grid.finish(String::new(), cancel)
}
