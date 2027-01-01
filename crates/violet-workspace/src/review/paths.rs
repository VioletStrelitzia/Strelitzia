//! Rank all candidates, even after the result cap. Cache only complete local
//! walks. Roots share one budget and a generation invalidated by file events.
use crate::{Cancel, Hit, Workspace, path_scorer, quick_label, remote, split_line};
use anyhow::Result;
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const CACHE_BYTES: usize = 4 << 20;
const AGE: Duration = Duration::from_secs(2);

// One allocation for ordinary relative names. No filesystem path contains
// NUL. Preserve non-Unicode names as native paths, never their lossy labels.
#[derive(Default)]
struct Names {
    utf8: String,
    native: Vec<Box<Path>>,
}
impl Names {
    fn push(&mut self, path: &Path, left: &mut usize) -> bool {
        let name = path.to_str();
        let cost = path.as_os_str().len()
            + if name.is_some() {
                1
            } else {
                size_of::<Box<Path>>()
            };
        let Some(n) = left.checked_sub(cost) else {
            return false;
        };
        *left = n;
        if let Some(name) = name {
            self.utf8.push_str(name);
            self.utf8.push('\0');
        } else {
            self.native.push(path.into());
        }
        true
    }
    fn paths(&self) -> impl Iterator<Item = &Path> {
        self.utf8
            .split_terminator('\0')
            .map(Path::new)
            .chain(self.native.iter().map(AsRef::as_ref))
    }
}
struct Listing {
    root: PathBuf,
    paused: crate::PausedFolders,
    when: Instant,
    paths: Arc<Names>,
    bytes: usize,
}
#[derive(Default)]
struct Cache {
    generation: u64,
    roots: Vec<Listing>,
}
impl Cache {
    fn left(&self) -> usize {
        CACHE_BYTES.saturating_sub(self.roots.iter().map(|r| r.bytes).sum::<usize>())
    }
}
#[derive(Default, Clone)]
pub struct PathCache(Arc<Mutex<Cache>>);
impl PathCache {
    pub fn invalidate(&self) {
        let mut cache = self.0.lock().unwrap();
        cache.generation = cache.generation.wrapping_add(1);
        cache.roots.clear();
    }

    /// Immutable, complete snapshots only. Never hold the lock across a callback,
    /// filesystem operation, or cancellation check. SFTP always uses a live walk.
    fn relative(
        &self,
        workspace: &mut Workspace,
        root: &Path,
        cancel: &Cancel,
        callback: &mut dyn FnMut(&mut Workspace, &Path) -> Result<bool>,
    ) -> Result<bool> {
        if workspace.paused.blocks(root) {
            return Ok(true);
        }
        let (epoch, cached, budget) = {
            let mut g = self.0.lock().unwrap();
            g.roots
                .retain(|r| r.when.elapsed() < AGE && r.paused == workspace.paused);
            let cached = g
                .roots
                .iter()
                .find(|r| r.root == *root)
                .map(|r| r.paths.clone());
            (g.generation, cached, g.left())
        };
        if let Some(cached) = cached {
            for path in cached.paths() {
                if cancel.stopped() {
                    return Ok(false);
                }
                if !callback(workspace, path)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        let overhead = root.as_os_str().len()
            + size_of::<Listing>()
            + size_of::<Names>()
            + 2 * size_of::<usize>();
        let mut remaining = budget.saturating_sub(overhead);
        let mut pending = (!remote(root) && remaining > 0).then(Names::default);
        let done = workspace.walk(root, cancel, |fs, p| {
            let relative = p.strip_prefix(root).unwrap_or(p);
            if !callback(fs, relative)? {
                return Ok(false);
            }
            if let Some(names) = &mut pending
                && !names.push(relative, &mut remaining)
            {
                pending = None;
            }
            Ok(!cancel.stopped())
        })?;
        if done
            && !cancel.stopped()
            && let Some(mut names) = pending
        {
            names.utf8.shrink_to_fit();
            names.native.shrink_to_fit();
            let bytes = budget - remaining;
            let mut g = self.0.lock().unwrap();
            if g.generation == epoch
                && g.left() >= bytes
                && !g.roots.iter().any(|r| r.root == *root)
            {
                g.roots.push(Listing {
                    root: root.to_owned(),
                    paused: workspace.paused.clone(),
                    when: Instant::now(),
                    paths: Arc::new(names),
                    bytes,
                })
            }
        }
        Ok(done)
    }

    pub(crate) fn visit(
        &self,
        fs: &mut Workspace,
        root: &Path,
        stop: &Cancel,
        visit: &mut dyn FnMut(&mut Workspace, &Path) -> Result<bool>,
    ) -> Result<bool> {
        if remote(root) {
            return fs.walk(root, stop, visit);
        }
        let mut full = PathBuf::new();
        self.relative(fs, root, stop, &mut |ctx, relative| {
            full.clear();
            full.push(root);
            full.push(relative);
            visit(ctx, &full)
        })
    }
    pub fn allocated(&self) -> usize {
        self.0.lock().map_or(0, |c| CACHE_BYTES - c.left())
    }

    pub fn best(
        &self,
        workspace: &mut Workspace,
        roots: &[PathBuf],
        query: &str,
        cancel: &Cancel,
        limit: usize,
    ) -> Result<Vec<Hit>> {
        if limit == 0 || query.is_empty() || cancel.stopped() {
            return Ok(vec![]);
        }
        let (needle, n) = split_line(query);
        let line = if query == needle { 0 } else { n };
        let mut score = path_scorer(needle);
        let mut best: BinaryHeap<(Reverse<u32>, &Path, Box<Path>)> = BinaryHeap::new();
        for (i, root) in roots
            .iter()
            .enumerate()
            .filter(|(_, r)| !remote(r))
            .chain(roots.iter().enumerate().filter(|(_, r)| remote(r)))
        {
            if cancel.stopped() {
                return Ok(vec![]);
            }
            if roots[..i].contains(root) {
                continue;
            }
            // Nested roots own their descendants. An entry in two walks must
            // not displace a distinct candidate from the bounded heap.
            let nested: Vec<_> = roots
                .iter()
                .filter(|p| *p != root)
                .filter_map(|p| p.strip_prefix(root).ok())
                .collect();
            let mut rank = |relative: &Path| {
                if nested.iter().any(|p| relative.starts_with(p)) {
                    return;
                }
                let name = relative.to_string_lossy();
                let Some(s) = score(Some(root), &name) else {
                    return;
                };
                let key = Reverse(s);
                let root = root.as_path();
                // Compare borrowed paths first. Broad queries can tie on
                // thousands of entries that will never enter the heap.
                if best.len() < limit {
                    best.push((key, root, relative.into()));
                } else if let Some(mut worst) = best.peek_mut()
                    && (key, root, relative) < (worst.0, worst.1, worst.2.as_ref())
                {
                    *worst = (key, root, relative.into());
                }
            };
            self.relative(workspace, root, cancel, &mut |_, path| {
                rank(path);
                Ok(true)
            })?;
        }
        if cancel.stopped() {
            return Ok(vec![]);
        }
        Ok(best
            .into_sorted_vec()
            .into_iter()
            .map(|(Reverse(score), root, relative)| {
                let path = if relative.as_os_str().is_empty() {
                    root.to_owned()
                } else {
                    root.join(relative)
                };
                Hit {
                    line,
                    label: quick_label(roots, root, &path),
                    path,
                    score,
                }
            })
            .collect())
    }
}

#[test]
fn ranking_precedes_truncation_and_cache_invalidation() {
    let temp = tempfile::tempdir().unwrap();
    let a = temp.path().join("a");
    let b = temp.path().join("b");
    for dir in [&a, &b] {
        std::fs::create_dir(dir).unwrap()
    }
    for n in 0..30 {
        std::fs::write(a.join(format!("num_{n}.md")), "").unwrap()
    }
    let path = b.join("num.md");
    std::fs::write(&path, "").unwrap();
    let c = PathCache::default();
    let mut fs = Workspace::default();
    let stop = Cancel::default();
    let out = c
        .best(&mut fs, &[a, b.clone()], "num.md:12", &stop, 3)
        .unwrap();
    assert_eq!(out.len(), 3);
    assert_eq!(out[0].path, path);
    assert_eq!(out[0].line, 12);
    std::fs::remove_file(path).unwrap();
    c.invalidate();
    assert!(c.best(&mut fs, &[b], "num", &stop, 1).unwrap().is_empty());
    stop.stop();
    assert!(
        c.best(&mut fs, &[temp.path().into()], "num", &stop, 1)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn multi_root_cache_keeps_unique_paths_labels_and_line_targets() {
    let temp = tempfile::tempdir().unwrap();
    let a = temp.path().join("alpha");
    let b = temp.path().join("乙");
    for dir in [&a, &b] {
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/main.rs"), "").unwrap();
    }
    let roots = [a.clone(), b.clone(), a.clone()];
    let c = PathCache::default();
    let mut fs = Workspace::default();
    let stop = Cancel::default();
    let rows = c.best(&mut fs, &roots, "main.rs:21", &stop, 2).unwrap();
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].path, rows[1].path);
    assert_ne!(rows[0].label, rows[1].label);
    assert!(rows.iter().all(|r| r.line == 21));
    let first = {
        let state = c.0.lock().unwrap();
        assert_eq!(state.roots.len(), 2);
        assert!(state.left() > 0);
        state.roots[0].paths.clone()
    };
    let query = r"乙\src\main.rs#L42";
    let rows = c.best(&mut fs, &roots, query, &stop, 2).unwrap();
    assert_eq!(rows[0].path, b.join("src/main.rs"));
    assert_eq!(rows[0].line, 42);
    assert!(Arc::ptr_eq(&first, &c.0.lock().unwrap().roots[0].paths));
    let recent = crate::quick_hits(&roots, std::iter::once(&rows[0].path), query);
    assert_eq!(recent[0].label, rows[0].label);
    assert_eq!(recent[0].score, rows[0].score);
    let nested = [a.clone(), a.join("src"), b];
    let rows = c.best(&mut fs, &nested, "main.rs", &stop, 2).unwrap();
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].path, rows[1].path);
    assert_eq!(
        c.best(&mut fs, &nested, "./src/main.rs:7", &stop, 1)
            .unwrap()[0]
            .path,
        a.join("src/main.rs")
    );
    c.invalidate();
    assert!(c.0.lock().unwrap().roots.is_empty());
}

#[test]
fn native_paths_and_budget_boundaries_round_trip() {
    let mut paths = Names::default();
    let mut left = 4;
    assert!(paths.push(Path::new("字"), &mut left));
    assert!(!paths.push(Path::new("b"), &mut left));
    assert_eq!(paths.paths().collect::<Vec<_>>(), [Path::new("字")]);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(std::ffi::OsStr::from_bytes(b"raw\xff"));
        assert!(paths.push(path, &mut 100));
        assert_eq!(paths.paths().last().unwrap(), path);
    }
}
