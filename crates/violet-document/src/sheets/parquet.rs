//! Metadata-only Parquet reader. Thrift Compact field IDs for the schema
//! are stable. Skip unknown fields with bounded nesting, no generic object tree,
//! no data-page decompression or calls to user-provided extension types.
use super::*;
use std::io::{Seek, SeekFrom};

const BAD_FOOTER: &str = "Invalid Parquet metadata";

struct Compact<'a> {
    bytes: &'a [u8],
    budget: usize,
}
impl<'a> Compact<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (v, rest) = self.bytes.split_at_checked(n).context(BAD_FOOTER)?;
        self.bytes = rest;
        Ok(v)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn var(&mut self) -> Result<u64> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let c = self.byte()?;
            ensure!(shift < 63 || c < 2, BAD_FOOTER);
            value |= u64::from(c & 127) << shift;
            if c < 128 {
                return Ok(value);
            }
        }
        bail!(BAD_FOOTER)
    }
    fn integer(&mut self) -> Result<i64> {
        let v = self.var()?;
        Ok((v >> 1) as i64 ^ -((v & 1) as i64))
    }
    fn field(&mut self, id: &mut i64) -> Result<Option<u8>> {
        let c = self.byte()?;
        if c == 0 {
            return Ok(None);
        }
        let delta = (c >> 4) as i64;
        *id = if delta == 0 {
            self.integer()?
        } else {
            *id + delta
        };
        ensure!((1..=32767).contains(id), BAD_FOOTER);
        Ok(Some(c & 15))
    }
    fn list(&mut self) -> Result<(u8, usize)> {
        let n = self.byte()?;
        let size = if n >= 240 {
            usize::try_from(self.var()?)?
        } else {
            (n >> 4) as usize
        };
        ensure!(size <= self.budget, LIMIT);
        Ok((n & 15, size))
    }
    fn skip(&mut self, kind: u8, depth: u8, element: bool) -> Result<()> {
        ensure!(depth < 32 && self.budget > 0, LIMIT);
        self.budget -= 1;
        match kind {
            1 | 2 if !element => (),
            1..=3 => {
                self.take(1)?;
            }
            4..=6 => {
                self.var()?;
            }
            7 => {
                self.take(8)?;
            }
            8 => {
                let n = usize::try_from(self.var()?)?;
                self.take(n)?;
            }
            9 | 10 => {
                let (ty, n) = self.list()?;
                for _ in 0..n {
                    self.skip(ty, depth + 1, true)?
                }
            }
            11 => {
                let n = usize::try_from(self.var()?)?;
                if n > 0 {
                    ensure!(n <= self.budget / 2, LIMIT);
                    let ty = self.byte()?;
                    for _ in 0..n {
                        self.skip(ty >> 4, depth + 1, true)?;
                        self.skip(ty & 15, depth + 1, true)?
                    }
                }
            }
            12 => {
                let mut id = 0;
                while let Some(ty) = self.field(&mut id)? {
                    self.skip(ty, depth + 1, false)?
                }
            }
            _ => bail!(BAD_FOOTER),
        }
        Ok(())
    }
}

#[derive(Default)]
struct Field {
    name: String,
    physical: Option<usize>,
    nullable: usize,
    children: usize,
    logical: Option<usize>,
    converted: Option<usize>,
}
impl Field {
    fn parse(input: &mut Compact<'_>) -> Result<Self> {
        let mut f = Self::default();
        let mut id = 0;
        while let Some(ty) = input.field(&mut id)? {
            match (id, ty) {
                (1, 5) => f.physical = Some(input.integer()?.try_into()?),
                (3, 5) => f.nullable = input.integer()?.try_into()?,
                (4, 8) => {
                    let len = usize::try_from(input.var()?)?;
                    ensure!(len <= 2048, LIMIT);
                    f.name = std::str::from_utf8(input.take(len)?)
                        .context(BAD_FOOTER)?
                        .into();
                }
                (5, 5) => f.children = input.integer()?.try_into()?,
                (6, 5) => f.converted = Some(input.integer()?.try_into()?),
                (10, 12) => {
                    let mut item = 0;
                    while let Some(t) = input.field(&mut item)? {
                        f.logical = Some(item.try_into()?);
                        input.skip(t, 0, false)?;
                    }
                }
                _ => input.skip(ty, 0, false)?,
            }
        }
        Ok(f)
    }
    fn physical(&self) -> &'static str {
        self.physical
            .and_then(|i| {
                [
                    "BOOLEAN",
                    "INT32",
                    "INT64",
                    "INT96",
                    "FLOAT",
                    "DOUBLE",
                    "BYTE_ARRAY",
                    "FIXED_LEN_BYTE_ARRAY",
                ]
                .get(i)
                .copied()
            })
            .unwrap_or("GROUP")
    }
    fn logical(&self) -> &'static str {
        if let Some(id) = self.logical {
            [
                "",
                "String",
                "Map",
                "List",
                "Enum",
                "Decimal",
                "Date",
                "Time",
                "Timestamp",
                "",
                "Integer",
                "Unknown",
                "JSON",
                "BSON",
                "UUID",
                "Float16",
                "Variant",
                "Geometry",
                "Geography",
            ]
            .get(id)
            .copied()
            .unwrap_or("")
        } else {
            self.converted
                .and_then(|i| {
                    [
                        "String",
                        "Map",
                        "Map key/value",
                        "List",
                        "Enum",
                        "Decimal",
                        "Date",
                        "Time",
                        "Time",
                        "Timestamp",
                        "Timestamp",
                        "uint8",
                        "uint16",
                        "uint32",
                        "uint64",
                        "int8",
                        "int16",
                        "int32",
                        "int64",
                        "JSON",
                        "BSON",
                        "Interval",
                    ]
                    .get(i)
                    .copied()
                })
                .unwrap_or("")
        }
    }
}

pub(super) fn schema(mut file: File, len: u64, cancel: &dyn Fn() -> bool) -> Result<Sheet> {
    let mut footer = [0u8; 8];
    ensure!(len > 12, BAD_FOOTER);
    file.read_exact(&mut footer[..4])?;
    ensure!(&footer[..4] == b"PAR1", BAD_FOOTER);
    file.seek(SeekFrom::End(-8))?;
    file.read_exact(&mut footer)?;
    ensure!(&footer[4..] == b"PAR1", BAD_FOOTER);
    let n = u32::from_le_bytes(footer[..4].try_into()?) as usize;
    ensure!(n as u64 <= len - 12 && n != 0, BAD_FOOTER);
    ensure!(n <= 8 << 20, "Parquet metadata exceeds 8 MiB");
    file.seek(SeekFrom::End(-8 - n as i64))?;
    let mut bytes = vec![0; n];
    file.read_exact(&mut bytes)?;
    parse(&bytes, cancel)
}

fn parse(bytes: &[u8], cancel: &dyn Fn() -> bool) -> Result<Sheet> {
    let mut input = Compact {
        bytes,
        budget: 1_000_000,
    };
    let mut id = 0;
    let mut rows = None;
    let mut columns = None;
    let mut groups = None;
    let mut grid = Grid {
        header: true,
        ..Grid::default()
    };
    for (col, label) in ["Field", "Storage", "Logical type", "Repetition"]
        .iter()
        .enumerate()
    {
        grid.push(col, label)?;
    }
    grid.commit();
    while let Some(ty) = input.field(&mut id)? {
        match (id, ty) {
            (2, 9) => {
                let (kind, n) = input.list()?;
                ensure!(kind == 12 && (1..=16_385).contains(&n), BAD_FOOTER);
                let mut stack: Vec<(String, usize)> = Vec::new();
                for i in 0..n {
                    if i % 128 == 0 {
                        ensure!(!cancel(), "Cancelled")
                    }
                    let f = Field::parse(&mut input)?;
                    if i == 0 {
                        columns = Some(f.children);
                        stack.push((String::new(), f.children));
                        continue;
                    }
                    while stack.last().is_some_and(|(_, n)| *n == 0) {
                        stack.pop();
                    }
                    let (prefix, remaining) = stack.last_mut().context(BAD_FOOTER)?;
                    *remaining -= 1;
                    let path = if prefix.is_empty() {
                        f.name.clone()
                    } else {
                        format!("{}.{}", prefix, f.name)
                    };
                    ensure!(path.len() < 4096 && stack.len() < 64, LIMIT);
                    let repeat = ["required", "optional", "repeated"]
                        .get(f.nullable)
                        .context(BAD_FOOTER)?;
                    for (col, s) in [path.as_str(), f.physical(), f.logical(), repeat]
                        .into_iter()
                        .enumerate()
                    {
                        ensure!(grid.push(col, s)?, LIMIT);
                    }
                    ensure!(grid.commit(), LIMIT);
                    if f.children > 0 {
                        stack.push((path, f.children))
                    }
                }
                ensure!(stack.iter().all(|(_, n)| *n == 0), BAD_FOOTER);
            }
            (3, 6) => rows = Some(u64::try_from(input.integer()?)?),
            (4, 9) => {
                let (kind, n) = input.list()?;
                ensure!(kind == 12, BAD_FOOTER);
                groups = Some(n);
                break;
            }
            _ => input.skip(ty, 0, false)?,
        }
    }
    let detail = format!(
        "{} × {} · {} RG",
        rows.context(BAD_FOOTER)?,
        columns.context(BAD_FOOTER)?,
        groups.context(BAD_FOOTER)?
    );
    grid.finish(detail, cancel)
}

#[test]
fn incomplete_metadata_and_excessive_nesting_are_rejected() {
    for bytes in [
        &[0u8][..],
        &[0x29, 0xfc, 0xff],
        &[0x29, 0x1c, 0x45, 0x80, 0x80],
        &[0x1c; 128],
    ] {
        assert!(parse(bytes, &|| false).is_err());
    }
}
