//! Bound local reads independently of file size. File matches are provisional
//! until the *entire* byte stream passes validation and has a digest.
use super::{Cancel, Digest, Engine, LINE_LIMIT, Pattern, Scan, Snippet, Source, expand, snippet};
use crate::{
    EDIT_LIMIT, archive_name, platform,
    storage::{UTF8_BOM, utf8_boundary},
};
use anyhow::{Result, ensure};
use std::{borrow::Cow, fs, io::Read, ops::Range, path::Path, sync::Arc};

const BLOCK: usize = 64 << 10;
type Disk = (bool, (u64, u64));

#[derive(Default)]
pub(super) struct Scratch {
    pub(super) read_bytes: u64,
    block: Vec<u8>,
    tail: String,
}

pub(super) struct Occurrence {
    pub range: Range<usize>,
    pub line: usize,
    pub column: usize,
    pub preview: Snippet,
    pub changed: Option<Snippet>,
    pub replacement: Option<String>,
}

pub(super) struct Matches<'a> {
    pub pattern: &'a Pattern,
    pub stop: &'a Cancel,
    pub writable: bool,
    pub slots: usize,
    pub remaining: usize,
    pub skipped: usize,
    pub limited: bool,
}

impl Matches<'_> {
    pub fn done(&self) -> bool {
        self.limited || self.stop.stopped()
    }

    // Feed the same physical-line machine as a file. A leaf can split
    // a search phrase, but only the incomplete line needs a scratch copy.
    pub fn rope(
        &mut self,
        text: &violet_core::Rope,
        base_line: usize,
        emit: &mut dyn FnMut(Occurrence),
    ) -> Result<()> {
        let mut state = Lines {
            number: base_line,
            ..Default::default()
        };
        let mut tail = String::new();
        let mut chunks = text.chunks().peekable();
        loop {
            let part = chunks.next().unwrap_or_default();
            let last = chunks.peek().is_none();
            state.feed(part, last, &mut tail, self, emit)?;
            if last || self.done() {
                return Ok(());
            }
        }
    }

    pub fn line(
        &mut self,
        text: &str,
        base: usize,
        line: usize,
        emit: &mut dyn FnMut(Occurrence),
    ) -> Result<()> {
        if text.len() > LINE_LIMIT {
            self.skipped += 1;
            return Ok(());
        }
        let pattern = self.pattern;
        let q = &pattern.query;
        let mut start = 0;
        let mut column = 1;
        let mut collect = |r: Range<usize>, caps: Option<&regex::Captures<'_>>| -> Result<bool> {
            if self.stop.stopped() {
                return Ok(false);
            }
            if self.slots == 0 {
                self.limited = true;
                return Ok(false);
            }
            self.slots -= 1;
            column += text[start..r.start].chars().count();
            start = r.start;
            let replacement = if let Some(value) = &q.replacement {
                let value = match caps {
                    Some(caps) => Cow::Owned(expand(value, caps, self.remaining)?),
                    None => Cow::Borrowed(value.as_str()),
                };
                ensure!(value.len() <= self.remaining, "Replacement exceeds 16 MiB");
                self.remaining -= value.len();
                (self.writable && text[r.clone()] != *value).then(|| value.into_owned())
            } else {
                None
            };
            emit(Occurrence {
                range: base + r.start..base + r.end,
                line,
                column,
                preview: snippet(text, r.clone(), None),
                changed: replacement
                    .as_ref()
                    .map(|repl| snippet(text, r, Some(repl))),
                replacement,
            });
            Ok(true)
        };
        // Captures allocate per line, even on a miss. Only the replacement
        // syntax needs them. Keep regex's own empty-match iteration semantics.
        match &pattern.engine {
            Engine::Literal(finder) => {
                for i in finder.find_iter(text.as_bytes()) {
                    if !collect(i..i + finder.needle().len(), None)? {
                        break;
                    }
                }
            }
            Engine::Regular(re) if pattern.captures => {
                if !re.is_match(text) {
                    return Ok(());
                }
                for caps in re.captures_iter(text) {
                    if !collect(caps.get(0).unwrap().range(), Some(&caps))? {
                        break;
                    }
                }
            }
            Engine::Regular(re) => {
                for m in re.find_iter(text) {
                    if !collect(m.range(), None)? {
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}

// Only a line crossing a block boundary needs scratch space. An oversized
// line is discarded until its terminator, but its bytes still count in offsets.
#[derive(Default)]
struct Lines {
    start: usize,
    number: usize,
    consumed: usize,
    cr: bool,
}

impl Lines {
    fn feed(
        &mut self,
        input: &str,
        last: bool,
        tail: &mut String,
        matches: &mut Matches<'_>,
        emit: &mut dyn FnMut(Occurrence),
    ) -> Result<()> {
        let bytes = input.as_bytes();
        let mut begin = usize::from(self.cr && bytes.first() == Some(&b'\n'));
        self.start += begin;
        self.cr = bytes.last() == Some(&b'\r');
        // Seek over runs of non-matching lines. Only complete lines inside this
        // block can use this hint. A split line always sees its joined text.
        let literal = !matches.pattern.query.regex;
        let mut candidate = None;
        let mut finish = |end: usize, next: usize| -> Result<bool> {
            // LF already consumed after CR, possibly in the previous block.
            if end < begin {
                return Ok(true);
            }
            if matches.done() {
                return Ok(false);
            }
            self.number += 1;
            if self.consumed + end - self.start > LINE_LIMIT {
                matches.skipped += 1;
            } else if tail.is_empty() {
                if literal && candidate.is_none_or(|i| i < begin) {
                    candidate = Some(
                        matches
                            .pattern
                            .engine
                            .first(input, begin)
                            .map_or(usize::MAX, |m| m.start),
                    );
                }
                if candidate.is_none_or(|i| i < end) {
                    matches.line(&input[begin..end], self.start, self.number, emit)?;
                }
            } else {
                append_line(tail, &input[begin..end]);
                matches.line(tail, self.start, self.number, emit)?;
            }
            tail.clear();
            begin = next;
            self.start = self.consumed + begin;
            Ok(true)
        };
        if memchr::memchr2(0x0b, 0x0c, bytes).is_none()
            && !memchr::memchr2_iter(0xc2, 0xe2, bytes).any(|i| {
                matches!(
                    &bytes[i..],
                    [0xc2, 0x85, ..] | [0xe2, 0x80, 0xa8 | 0xa9, ..]
                )
            })
        {
            for i in memchr::memchr2_iter(b'\r', b'\n', bytes) {
                let crlf = bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n');
                if !finish(i, i + 1 + usize::from(crlf))? {
                    return Ok(());
                }
            }
        } else {
            for (i, ch) in input.char_indices() {
                if matches!(
                    ch,
                    '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}' | '\x0b' | '\x0c'
                ) {
                    let crlf = ch == '\r' && bytes.get(i + 1) == Some(&b'\n');
                    if !finish(i, i + ch.len_utf8() + usize::from(crlf))? {
                        return Ok(());
                    }
                }
            }
        }
        if last {
            finish(input.len(), input.len())?;
        } else {
            self.consumed += input.len();
            if self.consumed - self.start <= LINE_LIMIT {
                append_line(tail, &input[begin..]);
            } else {
                tail.clear();
            }
        }
        Ok(())
    }
}

// Do not double a near-limit line to eight MiB for its last few bytes.
fn append_line(tail: &mut String, part: &str) {
    let len = tail.len() + part.len();
    if len > tail.capacity() && tail.capacity() > LINE_LIMIT / 2 {
        tail.reserve_exact(LINE_LIMIT - tail.len());
    }
    tail.push_str(part);
}

fn open(path: &Path) -> std::io::Result<Option<(fs::File, usize, Disk)>> {
    let entry = path.symlink_metadata()?;
    if !entry.is_file() || entry.len() > EDIT_LIMIT {
        return Ok(None);
    }
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() > EDIT_LIMIT {
        return Ok(None);
    }
    let info = platform::info(&file, &meta)?;
    Ok(Some((
        file,
        meta.len() as usize,
        (info.links == 1 && !meta.permissions().readonly(), info.id),
    )))
}

impl Scan<'_> {
    pub(super) fn local(&mut self, path: &Path, buf: &mut Scratch) -> Result<()> {
        let Ok(Some((mut file, len, disk))) = open(path) else {
            self.report.skipped += 1;
            return Ok(());
        };
        self.report.local_opens += 1;
        if len <= BLOCK {
            buf.block.clear();
            buf.block.reserve(len + 1);
            if file.take(len as u64 + 1).read_to_end(&mut buf.block).ok() != Some(len) {
                self.report.skipped += 1;
                return Ok(());
            }
            buf.read_bytes += buf.block.len() as u64;
            return self.disk(path, &buf.block, Some(disk));
        }
        let mut m = self.matcher(disk.0 && archive_name(path).is_none());
        // Release provisional memory batch by batch as the UI receives hits.
        // Keeping one growing Vec alive during transfer doubles the peak.
        let mut hits: Vec<Vec<Occurrence>> = Vec::new();
        let digest = buf.stream(&mut file, len, &mut m, &mut |hit| {
            if hits.last().is_none_or(|batch| batch.len() == 64) {
                hits.push(Vec::with_capacity(if hits.is_empty() { 4 } else { 64 }));
            }
            hits.last_mut().unwrap().push(hit);
        });
        if buf.tail.capacity() > 4 * BLOCK {
            buf.tail = String::new();
        }
        let Some(hash) = digest? else {
            self.report.skipped += usize::from(!self.stop.stopped());
            return Ok(());
        };
        if !hits.is_empty() {
            let src = Arc::new(Source {
                path: path.to_owned(),
                version: None,
                hash,
                disk: Some(disk.1),
                writable: m.writable,
            });
            for hit in hits.into_iter().flatten() {
                if self.stop.stopped() {
                    return Ok(());
                }
                self.push(&src, hit)
            }
        }
        self.finish(m);
        Ok(())
    }

    pub(super) fn disk(&mut self, path: &Path, bytes: &[u8], disk: Option<Disk>) -> Result<()> {
        let body = bytes.strip_prefix(UTF8_BOM).unwrap_or(bytes);
        let Ok(text) = simdutf8::basic::from_utf8(body) else {
            self.report.skipped += 1;
            return Ok(());
        };
        if memchr::memchr(0, body).is_some() {
            self.report.skipped += 1;
            return Ok(());
        }
        if !self.pattern.query.regex && self.pattern.engine.first(text, 0).is_none() {
            return Ok(());
        }
        let src = Arc::new(Source {
            path: path.to_owned(),
            version: None,
            hash: *blake3::hash(bytes).as_bytes(),
            disk: disk.map(|v| v.1),
            writable: disk.is_some_and(|v| v.0) && archive_name(path).is_none(),
        });
        let mut m = self.matcher(src.writable);
        Lines::default().feed(text, true, &mut String::new(), &mut m, &mut |hit| {
            self.push(&src, hit)
        })?;
        self.finish(m);
        Ok(())
    }
}

impl Scratch {
    fn stream(
        &mut self,
        file: &mut impl Read,
        len: usize,
        matches: &mut Matches<'_>,
        emit: &mut dyn FnMut(Occurrence),
    ) -> Result<Option<Digest>> {
        let mut lines = Lines::default();
        let mut hash = blake3::Hasher::new();
        self.tail.clear();
        self.block.resize(BLOCK + 4, 0);
        let mut left = len;
        let mut carry = 0;
        let mut result = Ok(());
        while left != 0 {
            if matches.stop.stopped() {
                return Ok(None);
            }
            let n = left.min(BLOCK);
            let read = &mut self.block[carry..carry + n];
            if file.read_exact(read).is_err() {
                return Ok(None);
            }
            self.read_bytes += n as u64;
            if memchr::memchr(0, read).is_some() {
                return Ok(None);
            }
            hash.update(read);
            let raw = &self.block[..carry + n];
            let end = if left == n {
                raw.len()
            } else {
                utf8_boundary(raw, raw.len() - 1)
            };
            let body = &raw[..end];
            let body = if left == len {
                body.strip_prefix(UTF8_BOM).unwrap_or(body)
            } else {
                body
            };
            let Ok(text) = simdutf8::basic::from_utf8(body) else {
                return Ok(None);
            };
            // A late binary byte or read error discards the entire file, even
            // after the hit cap or a provisional replacement error.
            if result.is_ok() && !matches.done() {
                result = lines.feed(text, left == n, &mut self.tail, matches, emit);
            }
            left -= n;
            carry = raw.len() - end;
            self.block.copy_within(end..end + carry, 0);
        }
        if file.read(&mut [0]).ok() != Some(0) || matches.stop.stopped() {
            return Ok(None);
        }
        result?;
        Ok(Some(*hash.finalize().as_bytes()))
    }
}
