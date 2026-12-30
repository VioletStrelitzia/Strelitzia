//! Snapshot locations are UTF-8 byte ranges in the editor text (without BOM).
//! Only the selected files are reopened for commit. Search never writes files.
use super::{Cancel, Digest, EDIT_LIMIT, Workspace, archive_name, platform, remote};
use anyhow::{Result, ensure};
use globset::{Glob, GlobSet, GlobSetBuilder};
use regex::{Regex, RegexBuilder};
use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};
use violet_core::{Rope, find::LIMIT};
mod changes;
mod paths;
pub use changes::{ChangeSet, Staged};
pub use paths::PathCache;
pub const OUTPUT_LIMIT: usize = 16 << 20;
pub const LINE_LIMIT: usize = 4 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub generation: u64,
    pub revision: u64,
}

#[derive(Clone)]
pub struct OpenText {
    pub text: Rope,
    pub version: Version,
    pub hash: Digest,
    pub base_line: usize,
    pub dirty: bool,
    pub writable: bool,
}

#[derive(Clone, Debug)]
pub struct Source {
    pub path: PathBuf,
    pub version: Option<Version>,
    pub hash: Digest,
    // File ID and link count are checked again immediately before staging.
    pub disk: Option<(u64, u64)>,
    pub writable: bool,
}

#[derive(Clone, Debug)]
pub struct Location {
    pub source: Arc<Source>,
    pub range: Range<usize>,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug)]
pub struct Snippet {
    pub text: String,
    pub focus: Range<usize>,
}
impl From<String> for Snippet {
    fn from(text: String) -> Self {
        Self { text, focus: 0..0 }
    }
}
#[derive(Clone, Debug)]
pub struct SearchHit {
    pub location: Location,
    pub preview: Snippet,
    pub changed: Option<Snippet>,
    pub replacement: Option<String>,
    pub checked: bool,
}

/// Name matches are navigation targets. They have no document offsets,
/// replacements, hashes or checkboxes and cannot enter a ChangeSet.
#[derive(Clone, Debug)]
pub struct NameHit {
    pub path: PathBuf,
    pub preview: Snippet,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchTarget {
    #[default]
    Both,
    Names,
    Contents,
}

pub enum Batch {
    Names(Vec<NameHit>),
    Contents(Vec<SearchHit>),
}

/// Files without a text buffer (e.g. images) are still searchable by name.
/// A virtual tab may supply a title instead of exposing its internal key.
pub struct SearchFile<'a> {
    pub path: &'a Path,
    pub title: Option<&'a str>,
    pub buffer: Option<&'a OpenText>,
}

#[derive(Default, Clone)]
pub struct Query {
    pub needle: String,
    pub replacement: Option<String>,
    pub include: String,
    pub exclude: String,
    pub exact_case: bool,
    pub word: bool,
    pub regex: bool,
    pub only_open: bool,
}

pub struct Pattern {
    query: Query,
    re: Regex,
    include: GlobSet,
    exclude: GlobSet,
}
#[derive(Default)]
pub struct Report {
    pub skipped: usize,
    pub limited: bool,
    pub hits: usize,
    pub names: usize,
    pub names_limited: bool,
}

fn globs(s: &str) -> Result<GlobSet> {
    ensure!(s.len() <= 4096, "File filter exceeds 4096 bytes");
    let mut set = GlobSetBuilder::new();
    for part in s.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        set.add(Glob::new(part)?);
    }
    Ok(set.build()?)
}

impl Query {
    pub fn compile(self) -> Result<Pattern> {
        ensure!(
            !self.needle.is_empty() && self.needle.len() <= 4096,
            "Search requires 1–4096 bytes"
        );
        ensure!(
            !self.needle.contains(['\0', '\n', '\r'])
                && self
                    .replacement
                    .as_ref()
                    .is_none_or(|s| !s.contains(['\0', '\n', '\r']) && s.len() <= OUTPUT_LIMIT),
            "Enter a single line without NUL"
        );
        let mut pattern = if self.regex {
            self.needle.clone()
        } else {
            regex::escape(&self.needle)
        };
        if self.word {
            pattern = format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}")
        }
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!self.exact_case)
            .size_limit(4 << 20)
            .build()?;
        Ok(Pattern {
            include: globs(&self.include)?,
            exclude: globs(&self.exclude)?,
            query: self,
            re,
        })
    }
}

fn identity(path: &Path) -> Result<(bool, (u64, u64))> {
    let m = path.symlink_metadata()?;
    ensure!(m.is_file(), "Not a regular file");
    let f = fs::File::open(path)?;
    let opened = f.metadata()?;
    ensure!(opened.is_file(), "Not a regular file");
    let info = platform::info(&f, &opened)?;
    Ok((info.links == 1 && !opened.permissions().readonly(), info.id))
}

fn snippet(text: &str, range: Range<usize>, replacement: Option<&str>) -> Snippet {
    // Reserve enough visible width for the match, including CJK and tabs.
    // Character widths are deliberately conservative. GPUI still shapes
    // the original text and highlights the actual UTF-8 range.
    let mut width = 0;
    let mut a = range.start;
    for (i, ch) in text[..range.start].char_indices().rev() {
        width += if ch == '\t' {
            4
        } else if ch.is_ascii() {
            1
        } else {
            2
        };
        if width > 17 {
            break;
        }
        a = i;
    }
    let mut out = String::new();
    if a > 0 {
        out.push('…')
    }
    out.push_str(&text[a..range.start]);
    let value = replacement.unwrap_or(&text[range.clone()]);
    let start = out.len();
    let mut tail = value.chars().chain(text[range.end..].chars());
    out.extend(tail.by_ref().take(120));
    let end = out.len().min(start + value.len());
    if tail.next().is_some() {
        out.push('…')
    }
    Snippet {
        text: out,
        focus: start..end,
    }
}

// Resolve numbered and named captures without allowing a small pattern like
// "$1$1..." to allocate an arbitrarily large replacement before the limit.
fn expand(template: &str, caps: &regex::Captures<'_>, budget: usize) -> Result<String> {
    let mut out = String::new();
    let mut t = template;
    while let Some(at) = t.find('$') {
        ensure!(out.len() + at <= budget, "Replacement exceeds 16 MiB");
        out.push_str(&t[..at]);
        t = &t[at + 1..];
        if let Some(rest) = t.strip_prefix('$') {
            out.push('$');
            t = rest;
            continue;
        }
        let key = if let Some(rest) = t.strip_prefix('{') {
            let (name, tail) = rest
                .split_once('}')
                .ok_or_else(|| anyhow::anyhow!("Unclosed capture"))?;
            t = tail;
            name
        } else {
            let len = t
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            if len == 0 {
                out.push('$');
                continue;
            }
            let (name, tail) = t.split_at(len);
            t = tail;
            name
        };
        let value = if let Ok(n) = key.parse::<usize>() {
            caps.get(n)
        } else {
            caps.name(key)
        };
        if let Some(m) = value {
            ensure!(out.len() + m.len() <= budget, "Replacement exceeds 16 MiB");
            out.push_str(m.as_str());
        }
    }
    ensure!(out.len() + t.len() <= budget, "Replacement exceeds 16 MiB");
    out.push_str(t);
    Ok(out)
}

struct Scan<'a, F> {
    pattern: &'a Pattern,
    stop: &'a Cancel,
    report: Report,
    remaining: usize,
    target: SearchTarget,
    names: Vec<NameHit>,
    batch: Vec<SearchHit>,
    emit: F,
}

impl<F: FnMut(Batch)> Scan<'_, F> {
    fn contents(&self) -> bool {
        self.target != SearchTarget::Names && !self.report.limited
    }
    fn names(&self) -> bool {
        self.target != SearchTarget::Contents && !self.report.names_limited
    }
    fn live(&self) -> bool {
        !self.stop.stopped() && (self.contents() || self.names())
    }
    fn flush(&mut self) {
        if self.stop.stopped() {
            return;
        }
        if !self.names.is_empty() {
            (self.emit)(Batch::Names(std::mem::take(&mut self.names)));
        }
        if !self.batch.is_empty() && !self.stop.stopped() {
            (self.emit)(Batch::Contents(std::mem::take(&mut self.batch)));
        }
    }
    fn filename(&mut self, path: &Path, title: Option<&str>) {
        if !self.names() {
            return;
        }
        let name = match title {
            Some(title) => Cow::Borrowed(title),
            None => match path.file_name() {
                Some(name) => name.to_string_lossy(),
                None => return,
            },
        };
        let Some(found) = self.pattern.re.find(&name) else {
            return;
        };
        if self.report.names == LIMIT {
            self.flush();
            self.report.names_limited = true;
            return;
        }
        self.names.push(NameHit {
            path: path.to_owned(),
            preview: snippet(&name, found.range(), None),
        });
        self.report.names += 1;
        if self.report.names == 1 || self.names.len() == 64 {
            self.flush()
        }
    }
    fn line(&mut self, source: &Arc<Source>, text: &str, base: usize, line: usize) -> Result<()> {
        if text.len() > LINE_LIMIT {
            self.report.skipped += 1;
            return Ok(());
        }
        let q = &self.pattern.query;
        let mut start = 0;
        let mut col = 1;
        for caps in self.pattern.re.captures_iter(text) {
            if self.stop.stopped() {
                break;
            }
            if self.report.hits == LIMIT {
                self.flush();
                self.report.limited = true;
                break;
            }
            let m = caps.get(0).unwrap();
            let r = m.range();
            col += text[start..r.start].chars().count();
            start = r.start;
            let replacement = if let Some(s) = &q.replacement {
                let repl = if q.regex {
                    expand(s, &caps, self.remaining)?
                } else {
                    s.clone()
                };
                ensure!(repl.len() <= self.remaining, "Replacement exceeds 16 MiB");
                self.remaining -= repl.len();
                (source.writable && m.as_str() != repl).then_some(repl)
            } else {
                None
            };
            self.batch.push(SearchHit {
                location: Location {
                    source: source.clone(),
                    range: base + r.start..base + r.end,
                    line,
                    column: col,
                },
                preview: snippet(text, r.clone(), None),
                changed: replacement
                    .as_ref()
                    .map(|repl| snippet(text, r, Some(repl))),
                checked: replacement.is_some(),
                replacement,
            });
            self.report.hits += 1;
            if self.report.hits == 1 || self.batch.len() == 64 {
                self.flush()
            }
        }
        Ok(())
    }
    fn buffer(&mut self, path: &Path, doc: &OpenText) -> Result<()> {
        let disk = doc.writable.then(|| identity(path).ok()).flatten();
        let src = Arc::new(Source {
            path: path.to_owned(),
            version: Some(doc.version),
            hash: doc.hash,
            disk: disk.map(|d| d.1),
            writable: disk.is_some_and(|d| d.0),
        });
        let mut offset = 0;
        for (n, line) in doc.text.lines().enumerate() {
            if self.stop.stopped() || !self.contents() {
                break;
            }
            if line.len_bytes() > LINE_LIMIT + 2 {
                self.report.skipped += 1;
            } else {
                let raw: Cow<'_, str> = line.into();
                self.line(
                    &src,
                    raw.trim_end_matches([
                        '\n', '\r', '\u{85}', '\u{2028}', '\u{2029}', '\x0b', '\x0c',
                    ]),
                    offset,
                    doc.base_line + n + 1,
                )?;
            }
            offset += line.len_bytes();
        }
        Ok(())
    }
    fn disk(&mut self, path: &Path, bytes: &[u8], disk: Option<(bool, (u64, u64))>) -> Result<()> {
        let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let Ok(text) = simdutf8::basic::from_utf8(body) else {
            self.report.skipped += 1;
            return Ok(());
        };
        if memchr::memchr(0, body).is_some() {
            self.report.skipped += 1;
            return Ok(());
        }
        if !self.pattern.query.regex && !self.pattern.re.is_match(text) {
            return Ok(());
        }
        let src = Arc::new(Source {
            path: path.to_owned(),
            version: None,
            hash: *blake3::hash(bytes).as_bytes(),
            disk: disk.map(|v| v.1),
            writable: disk.is_some_and(|v| v.0) && archive_name(path).is_none(),
        });
        let mut begin = 0;
        let mut n = 1;
        for (i, ch) in text.char_indices() {
            if !matches!(
                ch,
                '\r' | '\n' | '\u{85}' | '\u{2028}' | '\u{2029}' | '\x0b' | '\x0c'
            ) {
                continue;
            }
            if i < begin {
                continue;
            }
            if self.stop.stopped() || !self.contents() {
                return Ok(());
            }
            self.line(&src, &text[begin..i], begin, n)?;
            begin = i + ch.len_utf8() + usize::from(ch == '\r' && body.get(i + 1) == Some(&b'\n'));
            n += 1;
        }
        if !self.stop.stopped() && self.contents() {
            self.line(&src, &text[begin..], begin, n)?
        }
        Ok(())
    }
}

impl Pattern {
    fn accepts(&self, path: &Path) -> bool {
        let matches =
            |s: &GlobSet| s.is_match(path) || path.file_name().is_some_and(|p| s.is_match(p));
        (self.include.is_empty() || matches(&self.include)) && !matches(&self.exclude)
    }
    /// Content-only entry point for callers that operate on text locations.
    pub fn run(
        &self,
        fs: &mut Workspace,
        roots: &[PathBuf],
        open: &[(PathBuf, OpenText)],
        stop: &Cancel,
        mut emit: impl FnMut(Vec<SearchHit>),
    ) -> Result<Report> {
        let files = open.iter().map(|(path, buffer)| SearchFile {
            path,
            title: None,
            buffer: Some(buffer),
        });
        self.search(fs, roots, files, stop, SearchTarget::Contents, |batch| {
            if let Batch::Contents(hits) = batch {
                emit(hits)
            }
        })
    }

    /// Visit once and match the basename before opening the file. Stop reading
    /// contents at the text cap without hiding later names, and vice versa.
    pub fn search<'a>(
        &self,
        fs: &mut Workspace,
        roots: &[PathBuf],
        open: impl Iterator<Item = SearchFile<'a>>,
        stop: &Cancel,
        target: SearchTarget,
        emit: impl FnMut(Batch),
    ) -> Result<Report> {
        let mut scan = Scan {
            target: if self.query.replacement.is_some() {
                SearchTarget::Contents
            } else {
                target
            },
            names: vec![],
            pattern: self,
            stop,
            report: Report::default(),
            remaining: OUTPUT_LIMIT,
            batch: vec![],
            emit,
        };
        if self.query.only_open {
            for SearchFile {
                path,
                title,
                buffer,
            } in open
            {
                if !scan.live() {
                    break;
                }
                let relative = title
                    .map(Path::new)
                    .or_else(|| roots.iter().find_map(|r| path.strip_prefix(r).ok()))
                    .unwrap_or(path);
                if self.accepts(relative) {
                    scan.filename(path, title);
                    if scan.live()
                        && scan.contents()
                        && let Some(doc) = buffer
                    {
                        scan.buffer(path, doc)?
                    }
                }
            }
        } else {
            let overlays: HashMap<_, _> =
                open.filter_map(|f| f.buffer.map(|b| (f.path, b))).collect();
            let mut seen = HashSet::new();
            let mut remote_budget = 64 << 20;
            let mut buf = vec![];
            for root in roots
                .iter()
                .filter(|p| !remote(p))
                .chain(roots.iter().filter(|p| remote(p)))
            {
                if !scan.live() {
                    break;
                }
                let overlapping = roots
                    .iter()
                    .filter(|r| root.starts_with(r) || r.starts_with(root))
                    .count()
                    > 1;
                fs.visit(root, stop, |fs, p| {
                    if !scan.live() {
                        return Ok(false);
                    }
                    if !self.accepts(p.strip_prefix(root).unwrap_or(p))
                        || (overlapping && !seen.insert(p.to_path_buf()))
                    {
                        return Ok(true);
                    }
                    scan.filename(p, None);
                    if !scan.live() || !scan.contents() {
                        return Ok(scan.live());
                    }
                    if let Some(doc) = overlays.get(p) {
                        scan.buffer(p, doc)?;
                    } else if remote(p) {
                        if let Some(bytes) = fs.search_bytes(p, &mut remote_budget, stop)? {
                            scan.disk(p, &bytes, None)?;
                        }
                    } else {
                        let read = (|| -> Result<_> {
                            let meta = p.symlink_metadata()?;
                            ensure!(
                                meta.is_file() && meta.len() <= EDIT_LIMIT,
                                "Skip oversize item"
                            );
                            let file = fs::File::open(p)?;
                            let meta = file.metadata()?;
                            ensure!(meta.is_file() && meta.len() <= EDIT_LIMIT, "File changed");
                            let info = platform::info(&file, &meta)?;
                            buf.clear();
                            file.take(EDIT_LIMIT + 1).read_to_end(&mut buf)?;
                            ensure!(buf.len() as u64 <= EDIT_LIMIT, "File grew");
                            Ok((info.links == 1 && !meta.permissions().readonly(), info.id))
                        })();
                        match read {
                            Ok(id) => scan.disk(p, &buf, Some(id))?,
                            Err(_) => scan.report.skipped += 1,
                        }
                        if buf.capacity() > 8 << 20 {
                            buf = Vec::new()
                        }
                    }
                    Ok(scan.live())
                })?;
            }
        }
        scan.flush();
        Ok(scan.report)
    }
}
/// File and content identities for declarations, backlinks and change previews.
pub fn local_snapshot(
    path: &Path,
    overlay: Option<&OpenText>,
    limit: usize,
) -> Result<(Arc<Source>, Rope)> {
    ensure!(path.is_absolute() && !remote(path), "Local file required");
    let (write, id) = identity(path)?;
    let (text, hash, version, writable) = if let Some(d) = overlay {
        ensure!(d.text.len_bytes() <= limit, "File too large");
        (d.text.clone(), d.hash, Some(d.version), d.writable)
    } else {
        ensure!(path.metadata()?.len() <= limit as u64, "File too large");
        let f = crate::load(path, 0)?;
        ensure!(
            !f.paged && f.path == path && f.rope.len_bytes() <= limit,
            "File changed"
        );
        (f.rope, f.hash, None, !f.readonly)
    };
    let src = Source {
        path: path.into(),
        version,
        hash,
        disk: Some(id),
        writable: write && writable && archive_name(path).is_none(),
    };
    Ok((Arc::new(src), text))
}

impl SearchHit {
    pub fn at(
        source: Arc<Source>,
        text: &Rope,
        range: Range<usize>,
        replacement: Option<String>,
    ) -> Self {
        let ln = text.byte_to_line(range.start);
        let line = ln + 1;
        let at = text.byte_to_char(range.start);
        let column = at - text.line_to_char(ln) + 1;
        let before = text.line_to_char(ln).max(at.saturating_sub(18));
        let after = text.line_to_char(line).min(at + 140);
        let excerpt = text.slice(before..after).to_string();
        let excerpt = excerpt.trim_end_matches(['\r', '\n']);
        let start = range.start - text.char_to_byte(before);
        let end = (start + range.len()).min(excerpt.len());
        let (preview, changed) = if start <= end {
            let old = snippet(excerpt, start..end, None);
            let next = replacement
                .as_ref()
                .map(|s| snippet(excerpt, start..end, Some(s)));
            (old, next)
        } else {
            (String::from(excerpt).into(), None)
        };
        let checked = source.writable && replacement.is_some();
        SearchHit {
            location: Location {
                source,
                line,
                column,
                range,
            },
            preview,
            changed,
            replacement: replacement.filter(|_| checked),
            checked,
        }
    }
}

pub fn local_paths(
    roots: &[PathBuf],
    stop: &Cancel,
    accept: impl Fn(&Path) -> bool,
) -> Result<(Vec<PathBuf>, bool)> {
    let mut list = vec![];
    let mut budget = 8usize << 20;
    let mut ws = Workspace::default();
    for root in roots.iter().filter(|r| r.is_absolute()) {
        if !ws.visit(root, stop, |_, p| {
            if accept(p) {
                let bytes = p.as_os_str().len() + size_of::<PathBuf>();
                if bytes > budget {
                    budget = 0;
                    return Ok(false);
                }
                budget -= bytes;
                list.push(p.to_owned());
            }
            Ok(!stop.stopped())
        })? {
            break;
        }
    }
    list.sort_unstable();
    list.dedup();
    Ok((list, budget == 0))
}

#[cfg(test)]
mod tests;
