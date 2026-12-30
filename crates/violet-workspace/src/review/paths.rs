//! The result cap limits memory, not the traversal order. An exact filename
//! late in the walk must outrank a large number of fuzzy matches.
use crate::{Cancel, Hit, Workspace, path_scorer, remote, split_line};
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
struct Listing {
    generation: u64,
    root: PathBuf,
    when: Instant,
    paths: Arc<Vec<PathBuf>>,
}
#[derive(Default, Clone)]
pub struct PathCache(Arc<Mutex<(u64, Option<Listing>)>>);
impl PathCache {
    pub fn invalidate(&self) {
        let mut cache = self.0.lock().unwrap();
        cache.0 = cache.0.wrapping_add(1);
        cache.1 = None;
    }

    pub fn best(
        &self,
        workspace: &mut Workspace,
        roots: &[PathBuf],
        query: &str,
        cancel: &Cancel,
        limit: usize,
    ) -> Result<Vec<Hit>> {
        if limit == 0 || query.is_empty() {
            return Ok(vec![]);
        }
        let (needle, n) = split_line(query);
        let mut score = path_scorer(needle);
        let mut best = BinaryHeap::new();
        for root in roots
            .iter()
            .filter(|p| !remote(p))
            .chain(roots.iter().filter(|p| remote(p)))
        {
            if cancel.stopped() {
                break;
            }
            let mut rank = |p: &Path| {
                let name = p.strip_prefix(root).unwrap_or(p).to_string_lossy();
                if let Some(s) = score(&name) {
                    let exact = p
                        .file_name()
                        .is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(needle));
                    let key = Reverse(if exact { u32::MAX } else { s });
                    if best.len() < limit
                        || best
                            .peek()
                            .is_some_and(|(worst, q): &(Reverse<u32>, PathBuf)| {
                                (key, p) < (*worst, q.as_path())
                            })
                    {
                        if best.len() == limit {
                            best.pop();
                        }
                        best.push((key, p.to_path_buf()));
                    }
                }
            };
            let (epoch, cached) = {
                let g = self.0.lock().unwrap();
                (
                    g.0,
                    g.1.as_ref()
                        .filter(|l| {
                            l.root == *root && l.generation == g.0 && l.when.elapsed() < AGE
                        })
                        .map(|l| l.paths.clone()),
                )
            };
            if let Some(cached) = cached {
                for p in cached.iter() {
                    if cancel.stopped() {
                        break;
                    }
                    rank(p)
                }
                continue;
            }
            let mut pending = Vec::new();
            let mut remaining = if remote(root) { 0 } else { CACHE_BYTES };
            let done = workspace.visit(root, cancel, |_, p| {
                rank(p);
                if remaining > 0 {
                    remaining =
                        remaining.saturating_sub(p.as_os_str().len() + size_of::<PathBuf>() * 2);
                    if remaining > 0 {
                        pending.push(p.to_path_buf())
                    } else {
                        pending.clear()
                    }
                }
                Ok(!cancel.stopped())
            })?;
            if done && !cancel.stopped() && remaining > 0 {
                let mut g = self.0.lock().unwrap();
                if g.0 == epoch {
                    g.1 = Some(Listing {
                        generation: epoch,
                        root: root.clone(),
                        when: Instant::now(),
                        paths: Arc::new(pending),
                    })
                }
            }
        }
        if cancel.stopped() {
            return Ok(vec![]);
        }
        let mut rows = best.into_sorted_vec();
        rows.dedup();
        Ok(rows
            .into_iter()
            .map(|(Reverse(score), path)| Hit {
                line: if query == needle { 0 } else { n },
                label: roots
                    .iter()
                    .find_map(|r| path.strip_prefix(r).ok())
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .into_owned(),
                path,
                score,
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
