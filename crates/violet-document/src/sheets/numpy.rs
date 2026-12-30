//! Parse the three literal NPY header keys directly. Never evaluate
//! Python, deserialize pickles or follow paths from a data file.
use super::*;
use std::{
    fmt::Write,
    io::{Seek, SeekFrom},
};

const INVALID: &str = "Invalid NumPy array";
const TYPE: &str = "Unsupported NumPy dtype";
const OBJECT: &str = "Object arrays are not supported. Pickle is never loaded.";

pub(super) fn file(file: &Mutex<File>, len: u64, cancel: &dyn Fn() -> bool) -> Result<Sheet> {
    let mut source = file.lock().map_err(|_| anyhow::anyhow!(INVALID))?;
    source.seek(SeekFrom::Start(0))?;
    read(BufReader::new(&mut *source), len, cancel)
}

struct Header {
    kind: u8,
    size: usize,
    little: bool,
    shape: Vec<usize>,
    count: usize,
    fortran: bool,
}

fn token<'a>(s: &mut &'a str, opening: char, closing: char) -> Result<&'a str> {
    let a = s.trim_start().strip_prefix(opening).context(INVALID)?;
    let (v, tail) = a.split_once(closing).context(INVALID)?;
    *s = tail.trim_start();
    Ok(v)
}
fn quoted<'a>(s: &mut &'a str) -> Result<&'a str> {
    let c = s.trim_start().chars().next().context(INVALID)?;
    ensure!(matches!(c, '\'' | '"'), TYPE);
    token(s, c, c)
}

impl Header {
    fn parse(mut raw: &str) -> Result<Self> {
        let mut entry = token(&mut raw, '{', '}')?.trim();
        ensure!(raw.is_empty(), INVALID);
        let (mut descr, mut shape, mut order) = (None, None, None);
        while !entry.is_empty() {
            let key = quoted(&mut entry)?;
            entry = entry.strip_prefix(':').context(INVALID)?.trim_start();
            match key {
                "descr" if descr.is_none() => descr = Some(quoted(&mut entry)?),
                "shape" if shape.is_none() => {
                    let s = token(&mut entry, '(', ')')?
                        .trim()
                        .trim_end_matches(',')
                        .trim();
                    let mut dims = Vec::new();
                    if !s.is_empty() {
                        for d in s.split(',') {
                            ensure!(dims.len() < 32, INVALID);
                            dims.push(d.trim().parse::<usize>().context(INVALID)?);
                        }
                    }
                    shape = Some(dims);
                }
                "fortran_order" if order.is_none() => {
                    if let Some(rest) = entry.strip_prefix("True") {
                        order = Some(true);
                        entry = rest.trim_start()
                    } else {
                        order = Some(false);
                        entry = entry.strip_prefix("False").context(INVALID)?.trim_start()
                    }
                }
                _ => bail!(INVALID),
            }
            if !entry.is_empty() {
                entry = entry.strip_prefix(',').context(INVALID)?.trim_start()
            }
        }
        let d = descr.context(INVALID)?;
        let little = match d.as_bytes().first() {
            Some(b'<' | b'|') => true,
            Some(b'>') => false,
            Some(b'=') => cfg!(target_endian = "little"),
            _ => bail!(TYPE),
        };
        let kind = *d.as_bytes().get(1).context(TYPE)?;
        ensure!(kind != b'O', OBJECT);
        let n = d.get(2..).context(TYPE)?.parse::<usize>().context(TYPE)?;
        let size = match (kind, n) {
            (b'b', 1)
            | (b'u' | b'i', 1 | 2 | 4 | 8)
            | (b'f', 2 | 4 | 8)
            | (b'c', 8 | 16)
            | (b'S', 1..=65536) => n,
            (b'U', 1..=16384) => n * 4,
            _ => bail!(TYPE),
        };
        let shape = shape.context(INVALID)?;
        let count = shape
            .iter()
            .try_fold(1usize, |a, &b| a.checked_mul(b))
            .context(INVALID)?;
        Ok(Self {
            shape,
            count,
            little,
            kind,
            size,
            fortran: order.context(INVALID)?,
        })
    }
    fn load(input: &mut impl Read, len: u64) -> Result<Self> {
        let mut prefix = [0u8; 8];
        input.read_exact(&mut prefix).context(INVALID)?;
        ensure!(&prefix[..6] == b"\x93NUMPY" && prefix[7] == 0, INVALID);
        let n = match prefix[6] {
            1 => 2,
            2 | 3 => 4,
            _ => bail!(INVALID),
        };
        let mut length = [0; 4];
        input.read_exact(&mut length[..n]).context(INVALID)?;
        let length = u32::from_le_bytes(length) as usize;
        ensure!((1..=65536).contains(&length), INVALID);
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes).context(INVALID)?;
        let header = Self::parse(std::str::from_utf8(&bytes).context(INVALID)?)?;
        let data_len = header.count.checked_mul(header.size).context(INVALID)?;
        ensure!(
            data_len.checked_add(8 + n + length) == Some(len as usize),
            INVALID
        );
        Ok(header)
    }
    fn info(&self) -> String {
        let kind = match self.kind {
            b'u' => "uint",
            b'i' => "int",
            b'f' => "float",
            b'c' => "complex",
            b'S' => "bytes",
            b'U' => "unicode",
            _ => "bool",
        };
        let n = match self.kind {
            b'U' => self.size / 4,
            b'S' => self.size,
            _ => self.size * 8,
        };
        let dtype = if self.kind == b'b' {
            kind.into()
        } else {
            format!("{kind}{n}")
        };
        let shape = if self.shape.is_empty() {
            "()".into()
        } else {
            self.shape
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(" × ")
        };
        format!(
            "{dtype} · {shape}{}",
            if self.fortran { " · F" } else { "" }
        )
    }
    fn value(&self, raw: &[u8], buf: &mut String) -> Result<()> {
        buf.clear();
        let number = |s: &[u8]| -> u64 {
            let mut val = [0; 8];
            if self.little {
                val[..s.len()].copy_from_slice(s);
                u64::from_le_bytes(val)
            } else {
                val[8 - s.len()..].copy_from_slice(s);
                u64::from_be_bytes(val)
            }
        };
        let float = |buf: &mut String, s: &[u8]| {
            let v = number(s);
            match s.len() {
                2 => write!(buf, "{}", half::f16::from_bits(v as u16).to_f32()),
                4 => write!(buf, "{}", f32::from_bits(v as u32)),
                _ => write!(buf, "{}", f64::from_bits(v)),
            }
        };
        match self.kind {
            b'b' => buf.push_str(if raw[0] == 0 { "False" } else { "True" }),
            b'u' => write!(buf, "{}", number(raw))?,
            b'i' => {
                let shift = 64 - 8 * self.size;
                let value = ((number(raw) << shift) as i64) >> shift;
                write!(buf, "{value}")?;
            }
            b'f' => float(buf, raw)?,
            b'c' => {
                let (re, im) = raw.split_at(self.size / 2);
                float(buf, re)?;
                if number(im) >> (im.len() * 8 - 1) == 0 {
                    buf.push('+')
                }
                float(buf, im)?;
                buf.push('j')
            }
            b'S' => {
                let end = raw.iter().rposition(|b| *b != 0).map_or(0, |p| p + 1);
                for &b in &raw[..end] {
                    if (32..127).contains(&b) {
                        buf.push(char::from(b))
                    } else {
                        write!(buf, "\\x{b:02x}")?
                    }
                }
            }
            b'U' => {
                for s in raw.as_chunks::<4>().0 {
                    buf.push(char::from_u32(number(s) as u32).unwrap_or('�'));
                }
                buf.truncate(buf.trim_end_matches('\0').len());
            }
            _ => bail!(TYPE),
        }
        Ok(())
    }

    fn physical_index(&self, mut logical: usize) -> usize {
        let mut at = 0;
        for dim in self.shape.iter().rev() {
            at = at * dim + logical % dim;
            logical /= dim;
        }
        at
    }
}

pub(super) fn read(mut input: impl Read, len: u64, cancel: &dyn Fn() -> bool) -> Result<Sheet> {
    let header = Header::load(&mut input, len)?;
    let mut result = Grid::default();
    let detail = header.info();
    if header.count == 0 {
        return result.finish(detail, cancel);
    }
    let cols = if header.shape.len() > 1 {
        *header.shape.last().unwrap()
    } else {
        1
    };
    let rows = header.count / cols;
    let transpose = header.fortran && header.shape.len() > 1;
    let mut bytes = if transpose {
        let size = header.count * header.size;
        ensure!(
            size <= MAX_BYTES,
            "Fortran array exceeds the transpose limit"
        );
        let mut payload = vec![0; size];
        input.read_exact(&mut payload).context(INVALID)?;
        payload
    } else {
        vec![0; header.size]
    };
    let mut field = String::new();
    'array: for row in 0..rows {
        if row % 64 == 0 {
            ensure!(!cancel(), "Cancelled")
        }
        if row >= MAX_ROWS || result.fields >= MAX_CELLS {
            result.partial = true;
            break;
        }
        for col in 0..cols.min(MAX_COLUMNS) {
            let raw = if transpose {
                let start = header.physical_index(row * cols + col) * header.size;
                &bytes[start..start + header.size]
            } else {
                input.read_exact(&mut bytes).context(INVALID)?;
                bytes.as_slice()
            };
            header.value(raw, &mut field)?;
            if !result.push(col, &field)? {
                break 'array;
            }
        }
        if !result.commit() {
            break;
        }
        if cols > MAX_COLUMNS {
            result.partial = true;
            break;
        }
    }
    if !result.partial {
        ensure!(input.read(&mut [0])? == 0, INVALID);
    }
    result.finish(detail, cancel)
}
