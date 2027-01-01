//! On-demand local navigation. No startup crawl, persisted content or server.
use super::*;
use crate::review::Reply;
use anyhow::{Result, ensure};
use std::collections::BTreeSet;
use violet_document::{code::Language, notes};
use ws::review::{self as search, OpenText, Report, SearchHit};

#[derive(Clone, Debug)]
pub enum Request {
    Language,
    Symbols(String, bool),
    Backlinks(PathBuf),
    Broken,
    Rename(PathBuf, PathBuf),
    Link(PathBuf, String, bool, bool),
}

impl Request {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Language => "Language server results",
            Self::Symbols(_, false) => "Workspace symbols",
            Self::Symbols(_, true) => "Declaration candidates",
            Self::Backlinks(_) => "Backlinks",
            Self::Broken => "Broken links",
            Self::Rename(..) => "Review renamed links",
            Self::Link(..) => "Link destinations",
        }
    }
}
fn unescape(s: &str) -> String {
    let mut bytes = vec![];
    let mut i = 0;
    while i < s.len() {
        if s.as_bytes()[i] == b'%'
            && let Some(hex) = s.get(i + 1..i + 3)
            && let Ok(n) = u8::from_str_radix(hex, 16)
        {
            bytes.push(n);
            i += 3;
        } else {
            bytes.push(s.as_bytes()[i]);
            i += 1;
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| s.to_owned())
}

fn normalize(p: &Path) -> PathBuf {
    let mut dest = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::ParentDir => {
                dest.pop();
            }
            std::path::Component::CurDir => {}
            _ => dest.push(c),
        }
    }
    dest
}
fn resolve(
    base: &Path,
    key: &str,
    wiki: bool,
    files: &BTreeSet<PathBuf>,
    roots: &[PathBuf],
    paused: &ws::PausedFolders,
) -> Vec<PathBuf> {
    if key.is_empty() {
        return vec![base.to_owned()];
    }
    let name = unescape(key);
    if name.contains('\0') || name.starts_with("//") {
        return vec![];
    }
    let file = Path::new(&name);
    let mut candidates = vec![file.to_path_buf()];
    if wiki && !markdown(file) {
        candidates.insert(0, PathBuf::from(format!("{name}.md")))
    }
    for dir in base
        .parent()
        .into_iter()
        .chain(roots.iter().map(|p| p.as_path()))
    {
        for candidate in &candidates {
            let p = dir.join(candidate);
            let path = normalize(&p);
            if !paused.blocks(&path) && (files.contains(&path) || (!wiki && path.is_file())) {
                return vec![path];
            }
        }
    }
    if !wiki || file.components().count() != 1 {
        return vec![];
    }
    files
        .iter()
        .filter(|p| p.file_name() == file.file_name() || p.file_stem() == Some(file.as_os_str()))
        .take(128)
        .cloned()
        .collect()
}
fn renamed_target(target: &str, new: &Path, wiki: bool) -> Option<String> {
    let end = target.find('#').unwrap_or(target.len());
    let old = &target[..end];
    let name = if wiki && !markdown(Path::new(old)) {
        new.file_stem()?
    } else {
        new.file_name()?
    };
    let name = name.to_str()?;
    if name.contains(['#', '[', ']', '|', '\\']) {
        return None;
    }
    let mut next = old
        .rsplit_once('/')
        .map_or_else(String::new, |(prefix, _)| format!("{prefix}/"));
    if wiki {
        next.push_str(name)
    } else {
        next.push_str(
            &name
                .replace('%', "%25")
                .replace(' ', "%20")
                .replace('(', "%28")
                .replace(')', "%29"),
        )
    }
    next.push_str(&target[end..]);
    Some(next)
}
fn is_code(p: &Path) -> bool {
    matches!(
        Language::for_extension(&extension(p)),
        Some(Language::Python | Language::Rust | Language::C | Language::Shell)
    )
}

mod semantic;
pub(crate) use semantic::Semantics;
#[derive(Default)]
pub(crate) struct Sources {
    pub paths: search::PathCache,
    pub semantics: Semantics,
    pub libraries: violet_workbench::citation::Libraries,
}

// hygiene: allow-long(reason="All query modes share one ordered scan and one bounded stream of navigation hits.")
pub fn scan(
    sources: Sources,
    req: &Request,
    roots: &[PathBuf],
    paused: &ws::PausedFolders,
    open: &[(PathBuf, OpenText)],
    stop: &Cancel,
    emit: &mut dyn FnMut(Vec<SearchHit>),
) -> Result<Report> {
    let code = matches!(req, Request::Symbols(..));
    let inventory =
        (!matches!(req, Request::Rename(..) | Request::Broken)).then_some(sources.paths);
    let (paths, incomplete) = search::local_paths_with(inventory, roots, paused, stop, |p| {
        if code { is_code(p) } else { markdown(p) }
    })?;
    let mut files: BTreeSet<_> = paths.into_iter().collect();
    let current: HashMap<_, _> = open.iter().map(|(p, t)| (p, t)).collect();
    if let Request::Rename(old, _) = req {
        files.insert(old.clone());
    }
    let read = |p: &PathBuf| {
        ensure!(!paused.blocks(p), "Resume the folder to open its files");
        search::local_snapshot(p, current.get(p).copied(), ANALYSIS_LIMIT)
    };
    let mut report = Report {
        skipped: usize::from(incomplete),
        ..Default::default()
    };
    let mut hits = vec![];
    let mut push = |hit: SearchHit| {
        if report.hits == violet_core::find::LIMIT {
            report.limited = true;
            return false;
        }
        hits.push(hit);
        report.hits += 1;
        if hits.len() == 64 || report.hits == 1 {
            emit(std::mem::take(&mut hits))
        }
        true
    };
    if let Request::Link(from, target, wiki, _) = req {
        let (name, anchor) = target.split_once('#').unwrap_or((target, ""));
        let paths = resolve(from, name, *wiki, &files, roots, paused);
        ensure!(!paths.is_empty(), "Link target not found");
        for p in paths {
            if stop.stopped() {
                break;
            }
            let (source, text) = read(&p)?;
            let range = if anchor.is_empty() {
                0..0
            } else if let Some(n) = anchor
                .strip_prefix('L')
                .and_then(|n| n.parse::<usize>().ok())
            {
                line_range(&text, n.saturating_sub(1))
            } else {
                let Some(r) = sources
                    .semantics
                    .resolve(&source, &text, stop)
                    .and_then(|v| v.heading(&unescape(anchor)))
                else {
                    continue;
                };
                r.start..r.start
            };
            push(SearchHit::at(source, &text, range, None));
        }
        ensure!(report.hits > 0, "Heading not found");
    } else {
        let mut bytes = 0usize;
        let mut anchors: HashMap<PathBuf, Arc<notes::SemanticIndex>> = HashMap::new();
        let mut held = 0;
        'work: for path in &files {
            if stop.stopped() {
                break;
            }
            if matches!(req,Request::Rename(old,_) if path==old) {
                continue;
            }
            if bytes >= 128 << 20 {
                report.skipped += 1;
                break;
            }
            let Ok((source, text)) = read(path) else {
                report.skipped += 1;
                continue;
            };
            bytes += text.len_bytes();
            if let Request::Symbols(query, exact) = req {
                let needle = query.to_lowercase();
                for range in
                    violet_document::declarations(&extension(path), &text, || stop.stopped())
                {
                    let symbol = text.byte_slice(range.clone());
                    if (*exact && symbol == query.as_str())
                        || (!exact && symbol.to_string().to_lowercase().contains(&needle))
                    {
                        let mut hit = SearchHit::at(source.clone(), &text, range, None);
                        hit.preview = symbol.chars().take(128).collect::<String>().into();
                        if !push(hit) {
                            break 'work;
                        }
                    }
                }
                continue;
            }
            if !text.chunks().any(|c| c.contains('[')) {
                continue;
            }
            let Some(semantic) = sources.semantics.resolve(&source, &text, stop) else {
                break;
            };
            for link in &semantic.links {
                if stop.stopped() {
                    break 'work;
                }
                let (name, fragment) = link.target.split_once('#').unwrap_or((&link.target, ""));
                let paths = if !link.wiki
                    && (fragment.starts_with("page=") || fragment.starts_with("chapter="))
                    && (tex::is_pdf(Path::new(name))
                        || violet_document::book::supported(Path::new(name)))
                {
                    match violet_workbench::citation::resolve(
                        &link.target,
                        path,
                        roots,
                        &sources.libraries,
                    ) {
                        Some(dest) if paused.blocks(&dest.path) => {
                            report.skipped += 1;
                            continue;
                        }
                        Some(dest) if dest.path.is_file() => vec![dest.path],
                        _ => Vec::new(),
                    }
                } else {
                    resolve(path, name, link.wiki, &files, roots, paused)
                };
                let resolved = paths.first().filter(|_| paths.len() == 1);
                let edit = match req {
                    Request::Backlinks(p) if resolved == Some(p) => None,
                    Request::Rename(old, new)
                        if resolved == Some(old) && link.inline && !name.is_empty() =>
                    {
                        let Some(to) = renamed_target(&link.target, new, link.wiki) else {
                            report.skipped += 1;
                            continue;
                        };
                        Some(to)
                    }
                    Request::Broken => {
                        if let Some(target) = resolved {
                            if fragment.is_empty()
                                || !markdown(target)
                                || fragment
                                    .strip_prefix('L')
                                    .is_some_and(|v| v.parse::<usize>().is_ok())
                            {
                                continue;
                            }
                            let anchor = unescape(fragment);
                            let valid = if let Some(index) = anchors.get(target) {
                                index.heading(&anchor).is_some()
                            } else {
                                if bytes >= 128 << 20 || anchors.len() >= 10_000 {
                                    report.skipped += 1;
                                    break 'work;
                                }
                                let Ok((stamp, t)) = read(target) else {
                                    report.skipped += 1;
                                    continue;
                                };
                                bytes += t.len_bytes();
                                let Some(index) = sources.semantics.resolve(&stamp, &t, stop)
                                else {
                                    break 'work;
                                };
                                held += index.bytes() + target.as_os_str().len();
                                if held > semantic::LIMIT {
                                    report.limited = true;
                                    report.skipped += 1;
                                    break 'work;
                                }
                                let valid = index.heading(&anchor).is_some();
                                anchors.insert(target.clone(), index);
                                valid
                            };
                            if valid {
                                continue;
                            }
                        }
                        None
                    }
                    _ => continue,
                };
                if !push(SearchHit::at(
                    source.clone(),
                    &text,
                    link.range.clone(),
                    edit,
                )) {
                    break 'work;
                }
            }
        }
    }
    if !hits.is_empty() && !stop.stopped() {
        emit(hits)
    }
    Ok(report)
}

impl Violet {
    pub(super) fn navigate_notes(&mut self, req: Request, cx: &mut Context<Self>) {
        self.dismiss();
        self.review.clear();
        let paused = self.navigation.paused.clone();
        let roots = self
            .roots
            .iter()
            .filter(|p| p.is_absolute() && !paused.blocks(p))
            .cloned()
            .collect::<Vec<_>>();
        let open = self.search_snapshots();
        self.review.folder = None;
        self.review.query = Default::default();
        if matches!(req, Request::Rename(..)) {
            self.review.query.replacement = Some(String::new())
        }
        let r = &mut self.review;
        if !matches!(req, Request::Link(..)) {
            self.docks.show(Side::Review);
        }
        let token = r.token.clone();
        let id = r.id;
        r.navigation = Some(req.clone());
        let cache = Sources {
            paths: r.paths.clone(),
            semantics: r.semantics.clone(),
            libraries: self.config.libraries.clone(),
        };
        r.busy = self.jobs.submit(false, move |out| {
            let result = scan(cache, &req, &roots, &paused, &open, &token, &mut |items| {
                let _ = out.send_blocking(Event::Review(id, Reply::Batch(items)));
            })
            .map_err(|e| e.to_string());
            if !token.stopped() {
                let _ = out.send_blocking(Event::Review(id, Reply::Complete(result)));
            }
        });
        if !r.busy {
            r.note = "Search queue busy".into()
        }
        cx.notify()
    }
    pub(super) fn symbols_query(&mut self, exact: bool, cx: &mut Context<Self>) {
        let symbol = self
            .panes
            .get(self.active)
            .map(|p| {
                let t = self.current().buffer.text();
                t.byte_slice(violet_document::code::identifier_at(t, p.cursor()))
                    .to_string()
            })
            .unwrap_or_default();
        if exact {
            if !symbol.is_empty() {
                self.navigate_notes(Request::Symbols(symbol, true), cx)
            }
        } else {
            self.palette(commands::Kind::ProjectSymbols, cx);
        }
    }
}

#[derive(Clone, Deserialize)]
pub(super) struct Server {
    executable: PathBuf,
    #[serde(default)]
    args: Vec<String>,
    language: Option<String>,
}
impl Violet {
    pub(super) fn language_definition(&mut self, cx: &mut Context<Self>) {
        use ws::definition::{Definition, lookup};
        if self.panes.is_empty() {
            return;
        }
        let path = self.pane().path.clone();
        let ext = extension(&path);
        let Some(server) = self.config.language_servers.get(&ext).cloned() else {
            self.message = "No language server configured".into();
            return;
        };
        let Some(root) = self
            .roots
            .iter()
            .filter(|p| {
                p.is_absolute() && path.starts_with(p) && !self.navigation.paused.intersects(p)
            })
            .max_by_key(|p| p.components().count())
            .cloned()
        else {
            self.message = "Select a local text file".into();
            return;
        };
        let t = self.current().buffer.text().clone();
        let position = self.pane().cursor();
        let open = self.search_snapshots();
        self.dismiss();
        self.docks.show(Side::Review);
        self.review.clear();
        self.review.folder = None;
        self.review.navigation = Some(Request::Language);
        self.review.query = Default::default();
        let token = self.review.token.clone();
        let id = self.review.id;
        self.review.busy = self.jobs.submit(false, move |tx| {
            let lang = server.language.as_deref().unwrap_or(match ext.as_str() {
                "rs" => "rust",
                "py" => "python",
                "cc" | "hpp" | "cxx" => "cpp",
                "sh" => "shellscript",
                _ => &ext,
            });
            let query = Definition {
                root: &root,
                server: &server.executable,
                args: &server.args,
                language: lang,
                file: &path,
                text: &t,
                position,
            };
            let result = lookup(query, &token)
                .map(|dest| {
                    let mut hits = vec![];
                    for item in dest {
                        let overlay = open.iter().find(|v| v.0 == item.path).map(|v| &v.1);
                        if let Ok((source, text)) =
                            search::local_snapshot(&item.path, overlay, ANALYSIS_LIMIT)
                            && let Some(start) = item.byte(&text)
                        {
                            let range = violet_document::code::identifier_at(&text, start);
                            hits.push(SearchHit::at(source, &text, range, None));
                        }
                    }
                    let report = Report {
                        hits: hits.len(),
                        ..Default::default()
                    };
                    if !token.stopped() {
                        let _ = tx.send_blocking(Event::Review(id, Reply::Batch(hits)));
                    }
                    report
                })
                .map_err(|e| e.to_string());
            if !token.stopped() {
                let _ = tx.send_blocking(Event::Review(id, Reply::Complete(result)));
            }
        });
        if !self.review.busy {
            self.review.note = "File queue busy".into()
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn note_links_anchors_ambiguity_and_review_only_rename() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = ws::canonicalize(temp.path())?;
        let a = dir.join("a.md");
        let b = dir.join("b.md");
        fs::write(
            &a,
            "[[b#中文|label]] [go](b.md#中文) [[missing]] [[b#不存在]]",
        )?;
        fs::write(&b, "## 中文\n")?;
        let scan_all = |r: Request| -> Result<Vec<SearchHit>> {
            let mut hits = vec![];
            scan(
                Default::default(),
                &r,
                std::slice::from_ref(&dir),
                &Default::default(),
                &[],
                &Cancel::default(),
                &mut |b| hits.extend(b),
            )?;
            Ok(hits)
        };
        assert_eq!(scan_all(Request::Broken)?.len(), 2);
        assert_eq!(scan_all(Request::Backlinks(b.clone()))?.len(), 3);
        let got = scan_all(Request::Link(a.clone(), "b#中文".into(), true, false))?;
        assert_eq!(got[0].location.source.path, b);
        let new = dir.join("新 文档.md");
        fs::rename(&b, &new)?;
        let hits = scan_all(Request::Rename(b, new))?;
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0].replacement.as_deref(), Some("新 文档#中文"));
        assert_eq!(hits[1].replacement.as_deref(), Some("新%20文档.md#中文"));
        assert!(fs::read_to_string(a)?.starts_with("[[b#"));
        Ok(())
    }
}
