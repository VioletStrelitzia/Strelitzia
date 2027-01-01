//! Literal PDF search over the same page boxes used for selection.
//! One cancellable extraction per 16-page batch at most.
use super::*;
use std::sync::Mutex;
use violet_reader::text::{MAX_MATCHES, MAX_PAGES, QueryPlan, SearchText, TextCache};

const BATCH: usize = 16;

#[derive(PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
    #[cfg(windows)]
    created: u64,
}
fn stamp(path: &Path) -> Option<Stamp> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    #[cfg(windows)]
    use std::os::windows::fs::MetadataExt;
    let m = std::fs::metadata(path).ok()?;
    Some(Stamp {
        size: m.len(),
        modified: m.modified().ok()?,
        #[cfg(unix)]
        identity: (m.dev(), m.ino(), m.ctime(), m.ctime_nsec()),
        #[cfg(windows)]
        created: m.creation_time(),
    })
}

#[derive(Default)]
struct Store {
    cache: TextCache,
    version: Option<Stamp>,
}
#[derive(Default)]
pub(crate) struct Words(Mutex<Store>);
impl Words {
    pub fn get(&self, page: usize) -> Option<Arc<[Word]>> {
        self.0.lock().ok()?.cache.get(page)
    }
    pub fn insert(&self, page: usize, words: Arc<[Word]>) {
        if let Ok(mut c) = self.0.lock() {
            c.cache.insert(page, words)
        }
    }
    pub fn bytes(&self) -> usize {
        self.0.lock().map_or(0, |c| c.cache.bytes())
    }
    pub fn clear(&self) {
        if let Ok(mut c) = self.0.lock() {
            c.cache.clear();
            c.version = None;
        }
    }
    fn begin(&self, path: &Path, needle: &str) -> QueryPlan {
        // Metadata access is on the search worker, never under a UI lock.
        let version = stamp(path);
        let Ok(mut store) = self.0.lock() else {
            return TextCache::default().refine(needle);
        };
        if version.is_none() || store.version != version {
            store.cache.clear();
            store.version = version;
        }
        store.cache.refine(needle)
    }
    fn save_batch(&self, plan: &QueryPlan) {
        if let Ok(mut c) = self.0.lock() {
            c.cache.remember(plan)
        }
    }
}

pub(super) fn search(
    pdf: &Pdf,
    q: &str,
    stop: &Cancel,
    mut publish: impl FnMut(Vec<Hit>),
) -> Result<Vec<Hit>> {
    scan(
        &pdf.words,
        &pdf.path,
        pdf.pages,
        q,
        stop,
        &mut |a, b| extract(pdf, a, b, stop),
        &mut publish,
    )
}

fn scan(
    store: &Words,
    path: &Path,
    pages: usize,
    q: &str,
    stop: &Cancel,
    extract: &mut dyn FnMut(usize, usize) -> Result<Vec<Vec<Word>>>,
    publish: &mut dyn FnMut(Vec<Hit>),
) -> Result<Vec<Hit>> {
    ensure!(q.len() <= 4096 && !q.is_empty(), "Invalid query length");
    let needle = q.to_lowercase();
    let mut plan = store.begin(path, &needle);
    let mut hits = Vec::new();
    let mut index = SearchText::default();
    let mut total = 0;
    let count = pages.min(MAX_PAGES);
    let mut skipped = 0;
    let mut reused = 0;
    for first in (1..=count).step_by(BATCH) {
        if stop.stopped() {
            break;
        }
        let end = (first + BATCH).min(count + 1);
        let mut cached: [Option<Arc<[Word]>>; BATCH] = std::array::from_fn(|_| None);
        let (mut lo, mut hi) = (end, first);
        // Keep references before inserting hits can evict their siblings.
        // Do not fragment the remaining range into one process per hole.
        {
            let mut state = store.0.lock().ok();
            if state.as_ref().is_some_and(|c| !c.cache.current(&plan)) {
                return Ok(vec![]);
            }
            for n in first..end {
                if plan.excludes(n) {
                    skipped += 1;
                } else if let Some(words) = state.as_mut().and_then(|c| c.cache.get(n)) {
                    cached[n - first] = Some(words);
                    reused += 1;
                } else {
                    lo = lo.min(n);
                    hi = n;
                }
            }
        }
        let mut batch = if lo <= hi {
            let v = extract(lo, hi)?;
            ensure!(v.len() == hi - lo + 1, "Incomplete PDF search batch");
            v
        } else {
            vec![]
        };
        for page in first..end {
            if stop.stopped() {
                return Ok(vec![]);
            }
            if plan.excludes(page) {
                continue;
            }
            let known = &cached[page - first];
            let words = known.as_deref().unwrap_or_else(|| &batch[page - lo]);
            index.rebuild(words);
            let previous = total;
            for range in index.matches(&needle) {
                let (a, b) = (range.start, range.end - 1);
                let label = join(&words[a.saturating_sub(4)..words.len().min(b + 8)], 200)
                    .replace('\n', " ");
                hits.push(Hit {
                    path: path.to_owned(),
                    line: page,
                    score: ((a as u32 + 1) << 16) | (b as u32 + 1),
                    label,
                });
                total += 1;
                if total == MAX_MATCHES {
                    break;
                }
            }
            if total == previous {
                plan.miss(page, words.is_empty());
            } else if known.is_none()
                && let Ok(mut state) = store.0.lock()
                && state.cache.current(&plan)
            {
                state
                    .cache
                    .insert(page, std::mem::take(&mut batch[page - lo]).into());
            }
            if total == MAX_MATCHES {
                store.save_batch(&plan);
                return Ok(hits);
            }
            if previous == 0 && total > 0 && page < count {
                publish(std::mem::take(&mut hits))
            }
        }
        store.save_batch(&plan);
        if !hits.is_empty() && end <= count {
            publish(std::mem::take(&mut hits))
        }
    }
    tracing::info!(
        work_skipped_text_pages = skipped,
        work_cached_text_pages = reused,
        "PDF search plan"
    );
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn word(text: &str) -> Word {
        Word {
            label: text.into(),
            coords: [0.1, 0.3, 0.6, 0.5],
            aspect: 0.75,
        }
    }
    #[test]
    fn longer_query_skips_misses_and_empty_scans_without_losing_late_hits() -> Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        let store = Words::default();
        let run = |term: &str| {
            let mut calls = vec![];
            let mut pages = vec![];
            let tail = scan(
                &store,
                file.path(),
                42,
                term,
                &Cancel::default(),
                &mut |from, to| {
                    calls.push((from, to));
                    Ok((from..=to)
                        .map(|n| match n {
                            4 => vec![word("数学")],
                            42 => vec![word("离散数学基础")],
                            23 => vec![word("地理")],
                            _ => vec![],
                        })
                        .collect())
                },
                &mut |items| pages.extend(items.into_iter().map(|h| h.line)),
            )
            .unwrap();
            pages.extend(tail.into_iter().map(|h| h.line));
            (pages, calls)
        };
        let cold = (vec![4, 42], vec![(1, 16), (17, 32), (33, 42)]);
        assert_eq!(run("数"), cold);
        assert_eq!(run("数学"), (vec![4, 42], vec![]));
        assert_eq!(run("离散数学"), (vec![42], vec![]));
        assert_eq!(run("离散数学基础"), (vec![42], vec![]));
        assert_eq!(run("地理"), (vec![23], vec![(23, 23)]));
        store.clear();
        assert_eq!(run("数学"), cold);
        std::fs::write(file.path(), b"replaced")?;
        assert_eq!(run("数学"), cold);
        Ok(())
    }
}
