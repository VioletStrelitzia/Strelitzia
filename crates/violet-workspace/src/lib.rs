//! File operations and cancellable workspace queries.
pub mod definition;
mod endpoint;
pub use endpoint::{Auth, Endpoint};
mod files;
mod git;
mod platform;
pub mod review;
mod service;
mod sftp;
#[cfg(feature = "module-export")]
pub use sftp::module_api;
mod storage;
mod tail;
pub mod utility;
use anyhow::{Result, ensure};
// The native transport only needs the ABI when built as the SSH module.
pub use files::*;
pub use git::*;
use grep_searcher::{BinaryDetection, SearcherBuilder, sinks::Lossy};
pub use notify::RecommendedWatcher;
use notify::{RecursiveMode, Watcher};
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{CaseMatching, Normalization, Pattern},
};
#[cfg(windows)]
pub use platform::winrt_path;
pub use platform::{
    canonicalize, config_path, is_running_binary, private_dir, profile_dir, state_dir,
};
pub use service::*;
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
pub use storage::*;
pub use tail::Tail;
#[cfg(all(feature = "ssh", not(feature = "module-export")))]
use violet_modules as _;

#[derive(Default, Clone)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    /// Distinguish a retired operation from a new request for the same area.
    pub fn same_request(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed)
    }
    pub fn stopped(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: OsString,
    pub dir: bool,
}
pub fn children(path: &Path, token: &Cancel, mut send: impl FnMut(Vec<Entry>)) -> Result<()> {
    let mut batch = Vec::with_capacity(256);
    for e in fs::read_dir(path)? {
        if token.stopped() {
            return Ok(());
        }
        let Ok(e) = e else { continue };
        let name = e.file_name();
        if name == ".git" {
            continue;
        }
        let Ok(kind) = e.file_type() else { continue };
        batch.push(Entry {
            dir: kind.is_dir(),
            name,
        });
        if batch.len() == 256 {
            send(std::mem::replace(&mut batch, Vec::with_capacity(256)))
        }
    }
    if !batch.is_empty() {
        send(batch)
    }
    Ok(())
}

pub fn watch(
    changed: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> notify::Result<RecommendedWatcher> {
    notify::recommended_watcher(move |e: notify::Result<notify::Event>| match e {
        Ok(e) if e.need_rescan() => changed(vec![]),
        Ok(e) if !e.kind.is_access() => changed(e.paths),
        Err(_) => changed(vec![]),
        _ => {}
    })
}
pub fn subscribe(w: &mut RecommendedWatcher, p: &Path, add: bool) -> notify::Result<()> {
    if add {
        w.watch(p, RecursiveMode::NonRecursive)
    } else {
        w.unwatch(p)
    }
}

#[derive(Debug, Clone)]
pub struct Hit {
    pub path: PathBuf,
    pub line: usize,
    pub label: String,
    pub score: u32,
}
pub fn split_line(s: &str) -> (&str, usize) {
    for sep in ["#L", ":"] {
        if let Some((name, n)) = s.rsplit_once(sep)
            && let Ok(n) = n.parse::<usize>()
        {
            return (name, n.max(1));
        }
    }
    (s, 1)
}

/// Match already known paths without touching the filesystem or opening an SSH session.
pub fn quick_hits<'a>(
    roots: &[PathBuf],
    paths: impl Iterator<Item = &'a PathBuf>,
    query: &str,
) -> Vec<Hit> {
    let (needle, line) = split_line(query);
    let mut score = path_scorer(needle);
    let mut hits: Vec<_> = paths
        .filter_map(|path| {
            let root = roots
                .iter()
                .map(PathBuf::as_path)
                .filter(|r| path.starts_with(r))
                .max_by_key(|r| r.as_os_str().len());
            let relative = root.and_then(|r| path.strip_prefix(r).ok()).unwrap_or(path);
            let score = score(root, &relative.to_string_lossy())?;
            let label =
                root.map_or_else(|| display_path(path), |root| quick_label(roots, root, path));
            Some(Hit {
                score,
                path: path.clone(),
                label,
                line: if needle == query { 0 } else { line },
            })
        })
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.score));
    hits
}

// Keep the workspace name visible when two roots contain e.g. src/main.rs.
fn quick_label(roots: &[PathBuf], root: &Path, path: &Path) -> String {
    let base = if roots.len() == 1 {
        root
    } else if roots
        .iter()
        .any(|r| r != root && r.file_name() == root.file_name())
    {
        return display_path(path);
    } else {
        root.parent().unwrap_or(root)
    };
    path.strip_prefix(base)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

fn basic_han(c: char) -> bool {
    matches!(c,'\u{3400}'..='\u{4dbf}'|'\u{4e00}'..='\u{9fff}')
}

// Smart case folding and accent removal cannot create a Han scalar. For
// a single positive atom, its Han characters must occur in source order,
// even if letters, combining marks or directory names appear in between.
fn required_han(needle: &str) -> Vec<char> {
    if needle
        .chars()
        .all(|c| basic_han(c) || c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
    {
        needle.chars().filter(|&c| basic_han(c)).take(8).collect()
    } else {
        Vec::new()
    }
}
fn ordered(mut name: &str, required: &[char]) -> bool {
    for &c in required {
        let Some(i) = name.find(c) else {
            return false;
        };
        name = &name[i + c.len_utf8()..];
    }
    true
}

fn path_units<'a>(name: &'a str, buf: &'a mut Vec<char>) -> Utf32Str<'a> {
    if name.is_ascii() {
        return Utf32Str::Ascii(name.as_bytes());
    }
    buf.clear();
    // Each scalar in this subset is a complete grapheme. Use the locked
    // matcher's full segmentation for any other scalar, including VS/ZWJ.
    for c in name.chars() {
        if !(c.is_ascii_graphic()
            || c == ' '
            || basic_han(c)
            || matches!(c,'\u{3000}'..='\u{301f}'|'\u{ff01}'..='\u{ff5e}'))
        {
            return Utf32Str::new(name, buf);
        }
        buf.push(c);
    }
    Utf32Str::Unicode(buf)
}

fn path_scorer(needle: &str) -> impl FnMut(Option<&Path>, &str) -> Option<u32> + use<> {
    let needle = needle
        .strip_prefix("./")
        .or_else(|| needle.strip_prefix(".\\"))
        .unwrap_or(needle);
    let needle = needle.replace(['/', '\\'], std::path::MAIN_SEPARATOR_STR);
    let pattern = Pattern::parse(&needle, CaseMatching::Smart, Normalization::Smart);
    let required = required_han(&needle);
    let mut matcher = None;
    let mut scratch = vec![];
    move |root, name| {
        // An explicit repository prefix also works for nested roots. Parse
        // path components only on a suffix match, not for every fuzzy miss.
        if let Some(root) = root
            && let Some(prefix) = needle
                .strip_suffix(name)
                .and_then(|p| p.strip_suffix(std::path::MAIN_SEPARATOR))
            && !prefix.is_empty()
            && root.ends_with(prefix)
        {
            return Some(u32::MAX);
        }
        if name.eq_ignore_ascii_case(&needle) {
            return Some(u32::MAX - 1 - u32::from(name != needle));
        }
        if !ordered(name, &required) {
            return None;
        }
        if let Some(base) = name.rsplit(std::path::MAIN_SEPARATOR).next()
            && base.eq_ignore_ascii_case(&needle)
        {
            return Some(u32::MAX - 3 - u32::from(base != needle));
        }
        pattern.score(
            path_units(name, &mut scratch),
            matcher.get_or_insert_with(|| Matcher::new(Config::DEFAULT.match_paths())),
        )
    }
}

pub fn search(
    roots: &[PathBuf],
    query: &str,
    full: bool,
    token: &Cancel,
    publish: impl FnMut(Vec<Hit>),
) -> Result<usize> {
    search_workspace(
        &mut Workspace::default(),
        roots,
        query,
        full,
        token,
        publish,
    )
}

pub fn search_workspace(
    files: &mut Workspace,
    roots: &[PathBuf],
    query: &str,
    full: bool,
    token: &Cancel,
    mut publish: impl FnMut(Vec<Hit>),
) -> Result<usize> {
    let (needle, line) = if full { (query, 1) } else { split_line(query) };
    let mut score = (!full).then(|| path_scorer(needle));
    let re = full
        .then(|| {
            grep_regex::RegexMatcherBuilder::new()
                .fixed_strings(true)
                .case_smart(true)
                .build(needle)
        })
        .transpose()?;
    let mut reader = SearcherBuilder::new()
        .binary_detection(BinaryDetection::quit(0))
        .heap_limit(Some(4 << 20))
        .line_number(true)
        .build();
    let mut count = 0usize;
    let mut batch = vec![];
    let mut sent = false;
    let mut emit = |h: Hit| {
        count += 1;
        batch.push(h);
        if !sent || batch.len() >= 64 {
            publish(std::mem::take(&mut batch));
            sent = true;
        }
        count < 10_000 && !token.stopped()
    };
    let mut remaining = 64 << 20;
    for root in roots
        .iter()
        .filter(|p| !remote(p))
        .chain(roots.iter().filter(|p| remote(p)))
    {
        let mut visit = |files: &mut Workspace, path: &Path| -> Result<bool> {
            if let Some(re) = &re {
                let mut more = true;
                let sink = Lossy(|ln, s: &str| {
                    more = emit(Hit {
                        path: path.into(),
                        line: ln as usize,
                        label: s.trim().chars().take(200).collect(),
                        score: 0,
                    });
                    Ok(more)
                });
                if remote(path) {
                    if let Some(bytes) = files.search_bytes(path, &mut remaining, token)? {
                        let _ = reader.search_slice(re, &bytes, sink);
                    }
                } else {
                    let _ = reader.search_path(re, path, sink);
                }
                return Ok(more);
            }
            let name = path.strip_prefix(root).unwrap_or(path).to_string_lossy();
            if let Some(score) = score.as_mut().and_then(|f| f(Some(root), &name))
                && !emit(Hit {
                    path: path.into(),
                    line,
                    label: name.into_owned(),
                    score,
                })
            {
                return Ok(false);
            }
            Ok(true)
        };
        if !files.visit(root, token, &mut visit)? {
            break;
        }
    }
    if !batch.is_empty() && !token.stopped() {
        publish(batch)
    }
    Ok(count)
}

impl Workspace {
    fn visit(
        &mut self,
        root: &Path,
        token: &Cancel,
        mut visit: impl FnMut(&mut Self, &Path) -> Result<bool>,
    ) -> Result<bool> {
        if let Some(paths) = self.paths.clone() {
            paths.visit(self, root, token, &mut visit)
        } else {
            self.walk(root, token, visit)
        }
    }
    fn walk(
        &mut self,
        root: &Path,
        token: &Cancel,
        mut visit: impl FnMut(&mut Self, &Path) -> Result<bool>,
    ) -> Result<bool> {
        self.walk_files(root, token, &mut visit)
    }
    // Search, navigation and path caching share one walker. Only the
    // per-file callback varies, never the filesystem and SFTP state machines.
    fn walk_files(
        &mut self,
        root: &Path,
        token: &Cancel,
        visit: &mut dyn FnMut(&mut Self, &Path) -> Result<bool>,
    ) -> Result<bool> {
        if !remote(root) {
            if self.paused.blocks(root) {
                return Ok(true);
            }
            let mut walk = ignore::WalkBuilder::new(root);
            walk.require_git(false);
            // Prune before descent, even when a containing directory is a
            // second open root. Never build a full listing just to filter it.
            if self.paused.intersects(root) {
                let skip = self.paused.clone();
                walk.filter_entry(move |entry| !skip.blocks(entry.path()));
            }
            for e in walk.build().flatten() {
                if token.stopped()
                    || (e.file_type().is_some_and(|f| f.is_file()) && !visit(self, e.path())?)
                {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        // Depth-first traversal keeps only the active chain of ignore rules.
        let mut dirs = vec![(root.to_owned(), 0)];
        let mut rules = Vec::new();
        let mut remaining = 20_000usize;
        let mut rule_bytes = 1 << 20;
        while let Some((dir, inherited)) = dirs.pop() {
            if token.stopped() {
                return Ok(false);
            }
            rules.truncate(inherited);
            let mut batch = vec![];
            self.children(&dir, token, |v| {
                batch.extend(
                    v.into_iter()
                        .take((remaining + 1).saturating_sub(batch.len())),
                )
            })?;
            ensure!(
                batch.len() <= remaining,
                "Remote search limited to 20,000 entries"
            );
            remaining -= batch.len();
            if batch.iter().any(|e| !e.dir && e.name == ".gitignore") {
                let bytes = self.bytes(&dir.join(".gitignore"), &mut rule_bytes, token)?;
                let mut builder = ignore::gitignore::GitignoreBuilder::new(&dir);
                for line in std::str::from_utf8(&bytes)?
                    .trim_start_matches('\u{feff}')
                    .lines()
                {
                    builder.add_line(None, line)?;
                }
                rules.push(builder.build()?);
            }
            for entry in batch {
                if token.stopped() {
                    return Ok(false);
                }
                if entry.name.as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let path = dir.join(entry.name);
                if rules
                    .iter()
                    .rev()
                    .map(|rule| rule.matched(&path, entry.dir))
                    .find(|m| !m.is_none())
                    .is_some_and(|m| m.is_ignore())
                {
                    continue;
                }
                if entry.dir {
                    dirs.push((path, rules.len()))
                } else if !visit(self, &path)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lazy_ignore_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("lib")).unwrap();
        fs::write(root.join(".gitignore"), "generated\n").unwrap();
        fs::write(root.join("generated"), "Hello").unwrap();
        fs::write(root.join("lib/hello.rs"), "first\nHello").unwrap();
        let token = Cancel::default();
        let mut direct = vec![];
        children(root, &token, |b| direct.extend(b)).unwrap();
        assert_eq!(direct.len(), 3);
        let mut hits = vec![];
        search(&[root.into()], "hello", true, &token, |b| hits.extend(b)).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 2);
        assert_eq!(
            search(&[root.into()], "hlo:13", false, &token, |b| assert_eq!(
                b[0].line,
                13
            ))
            .unwrap(),
            1
        );
        token.stop();
        assert_eq!(
            search(&[root.into()], "hello", true, &token, |_| panic!()).unwrap(),
            0
        );
    }
    #[test]
    fn git_path_spaces() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        assert!(
            Command::new("git")
                .args(["init", "-q", "-b", "violet"])
                .current_dir(p)
                .status()
                .unwrap()
                .success()
        );
        fs::write(p.join("a b"), "hi").unwrap();
        let repo = git(p).unwrap();
        assert_eq!(repo.branch, "violet");
        assert_eq!(repo.status(&p.join("a b")), Some("?"));
        let nested = p.join("nested");
        fs::create_dir_all(nested.join(".git")).unwrap();
        assert_eq!(repo_root(&nested).as_deref(), Some(p));
        let linked = p.join("linked");
        fs::create_dir(&linked).unwrap();
        fs::write(linked.join(".git"), "gitdir: ../.git\n").unwrap();
        assert_eq!(repo_root(&linked), Some(linked));
    }
}

#[test]
fn han_filter_and_fast_graphemes_preserve_path_scores() {
    let paths = [
        "目录/热力学与统计学.md",
        "统计观测与测量.md",
        "目/统/计/测/量.笔记",
        "系统统计（修订中）.md",
        "统\u{fe0f}计.md",
        "一起看📈🧑🏿‍🚀.md",
        "E\u{301}léphant.txt",
        "汉语 mixed Case_01—📖.tex",
        "ひらがな-統計。",
        "ASCII",
        "中\u{301}统计.csv",
        "A统1计.md",
        "abc/İ.K",
        "数学/观测 春.md",
        "人\u{200d}人",
        "中文/第1章 甲乙.书",
    ];
    let mut scratch = Vec::new();
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    for query in [
        "统学",
        "统计",
        "汉",
        "中m1",
        "*统",
        "观测 春",
        "!观测",
        "'测量",
        "^目",
        "数$",
        "i",
        "#1",
        "é",
        "E",
        "C_01",
        "1统",
        "A1",
        "统计2",
        "中A.文",
        "统统",
    ] {
        let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
        let mut score = path_scorer(query);
        for name in paths {
            let expected = pattern.score(Utf32Str::new(name, &mut scratch), &mut matcher);
            assert_eq!(score(None, name), expected, "{query} {name}");
        }
    }
}
