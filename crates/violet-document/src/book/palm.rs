//! Bounded, read-only PalmDOC and pre-KF8 Mobipocket. Decode a record at
//! a time to index chapter boundaries. Keep only offsets and the open file
//! after indexing. Visiting a chapter never decodes the earlier chapters.
use super::*;
use anyhow::anyhow;
use std::{
    io::{Seek, SeekFrom},
    ops::Range,
    sync::Mutex,
};

const INVALID: &str = "Invalid PalmDOC or MOBI book";
const TEXT_LIMIT: usize = 64 << 20;
const BLOCK_LIMIT: usize = 64 << 10;
const SECTION: usize = 384 << 10;

fn u16_at(data: &[u8], at: usize) -> Result<u16> {
    Ok(u16::from_be_bytes(
        data.get(at..at + 2).context(INVALID)?.try_into()?,
    ))
}
fn word(data: &[u8], at: usize) -> Result<usize> {
    Ok(u32::from_be_bytes(data.get(at..at + 4).context(INVALID)?.try_into()?) as usize)
}

struct Records {
    file: Mutex<File>,
    starts: Vec<u32>,
}
impl Records {
    fn open(mut file: File) -> Result<(Self, bool)> {
        let size = file.metadata()?.len();
        ensure!(size <= u32::MAX as u64, "Palm database too large");
        let mut pdb = [0u8; 78];
        file.read_exact(&mut pdb).context(INVALID)?;
        let html = matches!(&pdb[60..68], b"BOOKMOBI");
        ensure!(html || &pdb[60..68] == b"TEXtREAd", INVALID);
        let count = u16_at(&pdb, 76)? as usize;
        let mut index = vec![0; count * 8];
        file.read_exact(&mut index).context(INVALID)?;
        let mut starts = Vec::with_capacity(count + 1);
        for entry in index.as_chunks::<8>().0 {
            starts.push(word(entry, 0)? as u32);
        }
        starts.push(size as u32);
        ensure!(
            count >= 2
                && starts[0] as usize >= 78 + index.len()
                && starts.windows(2).all(|w| w[0] <= w[1]),
            INVALID
        );
        Ok((
            Self {
                file: Mutex::new(file),
                starts,
            },
            html,
        ))
    }
    fn get(&self, i: usize, limit: u64, buf: &mut Vec<u8>) -> Result<()> {
        let &begin = self.starts.get(i).context(INVALID)?;
        let &end = self.starts.get(i + 1).context(INVALID)?;
        let len = (end - begin) as u64;
        ensure!(len <= limit, "Book resource too large");
        buf.resize(len as usize, 0);
        let mut f = self.file.lock().map_err(|_| anyhow!(INVALID))?;
        f.seek(SeekFrom::Start(begin.into()))?;
        f.read_exact(buf).context(INVALID)
    }
}

#[derive(Clone, Copy)]
struct Format {
    compressed: bool,
    extra: u16,
    encoding: u32,
    html: bool,
}
impl Format {
    fn decode<'a>(&self, bytes: &'a [u8]) -> std::borrow::Cow<'a, str> {
        match self.encoding {
            1252 => {
                encoding_rs::WINDOWS_1252
                    .decode_without_bom_handling(bytes)
                    .0
            }
            936 => encoding_rs::GBK.decode_without_bom_handling(bytes).0,
            _ => String::from_utf8_lossy(bytes),
        }
    }
    fn unpack(&self, data: &[u8], out: &mut Vec<u8>) -> Result<()> {
        let bytes = body(data, self.extra)?;
        if !self.compressed {
            out.extend_from_slice(bytes);
            return Ok(());
        }
        let base = out.len();
        let mut i = 0;
        while i < bytes.len() {
            let c = bytes[i];
            i += 1;
            match c {
                0 | 9..=127 => out.push(c),
                1..=8 => {
                    let end = i + c as usize;
                    out.extend_from_slice(bytes.get(i..end).context(INVALID)?);
                    i = end;
                }
                128..=191 => {
                    let pair =
                        u16::from_be_bytes([c & 63, *bytes.get(i).context(INVALID)?]) as usize;
                    i += 1;
                    let back = pair >> 3;
                    ensure!(back > 0 && back <= out.len() - base, INVALID);
                    for _ in 0..3 + (pair & 7) {
                        out.push(out[out.len() - back]);
                    }
                }
                _ => out.extend_from_slice(&[b' ', c ^ 128]),
            }
            ensure!(out.len() - base <= BLOCK_LIMIT, "Book resource too large");
        }
        Ok(())
    }
}

// Record trailers encode their lengths backwards. Discard duplicated UTF-8
// overlap bytes last; the adjoining records reconstruct the original stream.
fn body(mut bytes: &[u8], flags: u16) -> Result<&[u8]> {
    for _ in 0..(flags >> 1).count_ones() {
        let mut size = 0usize;
        let mut found = false;
        for (i, &b) in bytes.iter().rev().take(4).enumerate() {
            size |= ((b & 127) as usize) << (7 * i);
            if b >= 128 {
                found = size > i;
                break;
            }
        }
        ensure!(found && size <= bytes.len(), INVALID);
        bytes = &bytes[..bytes.len() - size];
    }
    if flags & 1 != 0 {
        let size = 1 + (bytes.last().context(INVALID)? & 3) as usize;
        ensure!(size <= bytes.len(), INVALID);
        bytes = &bytes[..bytes.len() - size];
    }
    Ok(bytes)
}

pub(super) struct Palm {
    records: Records,
    format: Format,
    first_image: usize,
    offsets: Vec<usize>,
    sections: Vec<Range<usize>>,
}

pub(super) fn open(file: File, fallback: &str) -> Result<Book> {
    let (records, html) = Records::open(file)?;
    let mut header = Vec::new();
    records.get(0, 2 << 20, &mut header)?;
    let len = word(&header, 4)?;
    let records_count = u16_at(&header, 8)? as usize;
    ensure!(
        records_count > 0 && records_count + 1 < records.starts.len(),
        INVALID
    );
    ensure!(
        (1..=TEXT_LIMIT).contains(&len),
        "Palm book text exceeds 64 MiB or is empty"
    );
    if html {
        ensure!(
            u16_at(&header, 12)? == 0,
            "Encrypted books are not supported"
        );
    }
    let compressed = match u16_at(&header, 0)? {
        1 => false,
        2 => true,
        17480 => bail!("HUFF/CDIC compression requires conversion to EPUB"),
        _ => bail!("Unsupported PalmDOC compression"),
    };
    let mut format = Format {
        html,
        compressed,
        extra: 0,
        encoding: 1252,
    };
    let mut first_image = usize::MAX;
    let mut title = fallback.to_owned();
    if html {
        ensure!(header.get(16..20) == Some(b"MOBI"), INVALID);
        let hlen = word(&header, 20)?;
        ensure!(hlen >= 24 && hlen <= header.len() - 16, INVALID);
        let version = word(&header, 36)?;
        ensure!(version < 8, "KF8 books require conversion to EPUB");
        format.encoding = word(&header, 28)? as u32;
        ensure!(
            matches!(format.encoding, 65001 | 1252 | 936),
            "Unsupported MOBI text encoding"
        );
        if hlen >= 96 {
            let offset = word(&header, 84)?;
            let size = word(&header, 88)?;
            if (1..=4096).contains(&size)
                && let Some(bytes) = header.get(offset..offset + size)
            {
                let text = format.decode(bytes);
                if !text.trim().is_empty() {
                    title = text.chars().filter(|c| !c.is_control()).take(200).collect();
                }
            }
            let image = word(&header, 108)?;
            if image > records_count && image < records.starts.len() - 1 {
                first_image = image;
            }
        }
        if hlen >= 228 && version >= 5 {
            format.extra = u16_at(&header, 242)?;
        }
    }
    let mut book = Palm {
        records,
        format,
        first_image,
        offsets: Vec::with_capacity(records_count + 1),
        sections: Vec::new(),
    };
    let mut hash = blake3::Hasher::new();
    hash.update(b"Palm-v1").update(&header);
    let mut contents = Vec::new();
    let mut block = Vec::new();
    let mut text = Vec::new();
    let mut base = 0;
    for i in 1..=records_count {
        ensure!(base + text.len() < len, INVALID);
        book.offsets.push(base + text.len());
        book.records.get(i, BLOCK_LIMIT as u64, &mut block)?;
        let start = text.len();
        format.unpack(&block, &mut text)?;
        ensure!(text.len() > start && base + text.len() <= len + 8, INVALID);
        if i == records_count {
            ensure!(base + text.len() >= len && base <= len, INVALID);
            text.truncate(len - base);
        }
        hash.update(&text[start..]);
        if text.len() >= SECTION || i == records_count {
            let mut end = text.len();
            if i < records_count {
                let split = if html { b'>' } else { b'\n' };
                end = text
                    .iter()
                    .rposition(|&b| b == split)
                    .map_or(end, |p| p + 1);
                if end < SECTION / 2 {
                    end = text.len();
                    if format.encoding == 65001 {
                        // Keep incomplete multibyte characters for the next window.
                        let tail = &text[end.saturating_sub(4)..];
                        if let Some(p) = tail.iter().rposition(|b| b & 0xc0 != 0x80)
                            && let Err(e) = std::str::from_utf8(&tail[p..])
                            && e.error_len().is_none()
                        {
                            end -= tail.len() - p;
                        }
                    }
                }
            }
            book.index(&text[..end], base, &mut contents)?;
            text.drain(..end);
            base += end;
        }
    }
    book.offsets.push(len);
    ensure!(!book.sections.is_empty(), "Book has no readable chapters");
    Ok(Book {
        id: *hash.finalize().as_bytes(),
        title,
        format: if html { "MOBI" } else { "PalmDOC" },
        contents,
        source: Source::Palm(Box::new(book)),
    })
}

impl Palm {
    fn index(&mut self, raw: &[u8], base: usize, contents: &mut Vec<Toc>) -> Result<()> {
        let mut start = 0;
        let mut push = |start: usize, end: usize| -> Result<()> {
            if end <= start {
                return Ok(());
            }
            let slice = &raw[start..end];
            let text = self.format.decode(slice);
            let label = if self.format.html {
                flow::palm::label(&text)?
            } else {
                text.trim()
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(72)
                    .collect()
            };
            if label.is_empty() {
                return Ok(());
            }
            ensure!(self.sections.len() < MAX_SECTIONS, "Too many chapters");
            let section = self.sections.len();
            self.sections.push(base + start..base + end);
            contents.push(Toc {
                label,
                section,
                depth: 0,
                fragment: String::new(),
                offset: 0,
            });
            Ok(())
        };
        if self.format.html {
            for (at, _) in raw.iter().enumerate().filter(|(_, b)| **b == b'<') {
                let s = &raw[at..];
                if s.get(..14)
                    .is_some_and(|p| p.eq_ignore_ascii_case(b"<mbp:pagebreak"))
                    || s.get(1..4).is_some_and(|p| {
                        p[0].eq_ignore_ascii_case(&b'h')
                            && matches!(p[1], b'1'..=b'3')
                            && matches!(p[2], b' ' | b'>')
                    })
                {
                    push(start, at)?;
                    start = at;
                }
            }
        } else {
            for (at, _) in raw.iter().enumerate().filter(|(_, b)| **b == 12) {
                push(start, at)?;
                start = at + 1;
            }
        }
        push(start, raw.len())
    }
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.records.starts.capacity() * 4
            + self.offsets.capacity() * size_of::<usize>()
            + self.sections.capacity() * size_of::<Range<usize>>()
    }
    pub(super) fn count(&self) -> usize {
        self.sections.len()
    }
    pub(super) fn size(&self, i: usize) -> u64 {
        self.sections.get(i).map_or(0, |r| r.len() as u64)
    }
    pub(super) fn chapter(&self, key: u64, i: usize) -> Result<Chapter> {
        let range = self.sections.get(i).context("No such chapter")?;
        let first = self
            .offsets
            .partition_point(|&off| off <= range.start)
            .saturating_sub(1);
        let last = self.offsets.partition_point(|&off| off < range.end);
        let mut buf = Vec::with_capacity(range.len() + 4096);
        let mut raw = Vec::new();
        for index in first..last {
            self.records.get(index + 1, BLOCK_LIMIT as u64, &mut raw)?;
            self.format.unpack(&raw, &mut buf)?;
            ensure!(
                buf.len() <= SECTION + BLOCK_LIMIT * 3,
                "Book resource too large"
            );
        }
        let base = self.offsets[first];
        let text = self.format.decode(
            buf.get(range.start - base..range.end - base)
                .context(INVALID)?,
        );
        if !self.format.html {
            return Ok(flow::palm::plain(&text));
        }
        let image = |s: &str| {
            let n = s.parse::<usize>().ok()?.checked_sub(1)?;
            let id = self.first_image.checked_add(n)?;
            (id < self.records.starts.len() - 1).then_some(id)
        };
        let link = |s: &str| {
            let dest = s.parse::<usize>().ok()?;
            if dest >= *self.offsets.last()? {
                return None;
            }
            let index = self
                .sections
                .partition_point(|r| r.start <= dest)
                .saturating_sub(1);
            Some(format!("{index}:"))
        };
        flow::palm::html(
            &text,
            flow::Resolver {
                image: &image,
                link: &link,
                key,
            },
        )
    }
    pub(super) fn image(&self, index: usize) -> Result<Vec<u8>> {
        ensure!(index >= self.first_image, "Missing image");
        let mut data = Vec::new();
        self.records.get(index, IMAGE_LIMIT, &mut data)?;
        Ok(data)
    }
}

#[test]
fn palm_literals_overlap_trailers_and_invalid_offsets() -> Result<()> {
    let format = Format {
        compressed: true,
        extra: 0,
        encoding: 65001,
        html: true,
    };
    let mut v = Vec::new();
    format.unpack(&[b'a', b'b', 0x80, 0x12, 0xc1, 2, 0xff, 0xe8], &mut v)?;
    assert_eq!(v, b"abababa A\xff\xe8");
    assert!(format.unpack(&[0x80, 8], &mut v).is_err());
    assert!(format.unpack(&[0x80, 0], &mut v).is_err());
    assert!(format.unpack(&[3, 2], &mut v).is_err());
    assert_eq!(body(b"ABCx\x01y\x82", 3)?, b"ABC");
    assert!(body(&[0x84], 2).is_err());
    assert!(body(&[], 1).is_err());
    Ok(())
}
