//! The PDF search UI runs a new literal query as the user types. When the
//! new folded string contains an earlier one, a proven miss stays a miss.
//! Store only negative evidence. Unvisited pages are always candidates.
use super::*;

const HISTORY: usize = 4;
const QUERY_LIMIT: usize = 4096;
#[derive(Default, Clone, Copy)]
struct Pages([u64; MAX_PAGES / 64]);

impl Pages {
    fn set(&mut self, n: usize) {
        if (1..=MAX_PAGES).contains(&n) {
            self.0[(n - 1) / 64] |= 1 << ((n - 1) % 64);
        }
    }
    fn has(&self, n: usize) -> bool {
        (1..=MAX_PAGES).contains(&n) && self.0[(n - 1) / 64] & (1 << ((n - 1) % 64)) != 0
    }
    fn merge(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a |= b;
        }
    }
}

#[derive(Default)]
pub(super) struct History {
    blank: Pages,
    missed: VecDeque<(Arc<str>, Pages)>,
}
impl History {
    pub(super) fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.missed.capacity() * size_of::<(Arc<str>, Pages)>()
            + self
                .missed
                .iter()
                .map(|(s, _)| s.len() + 2 * size_of::<usize>())
                .sum::<usize>()
    }
}

pub struct QueryPlan {
    epoch: u64,
    term: Arc<str>,
    excluded: Pages,
    blank: Pages,
}
impl QueryPlan {
    pub fn excludes(&self, page: usize) -> bool {
        self.excluded.has(page)
    }
    pub fn miss(&mut self, page: usize, empty: bool) {
        self.excluded.set(page);
        if empty {
            self.blank.set(page);
        }
    }
}

impl TextCache {
    /// Both terms must be the exact folded strings passed to SearchText.
    pub fn refine(&self, term: &str) -> QueryPlan {
        let mut excluded = Pages::default();
        if let Some(history) = &self.history {
            excluded = history.blank;
            for (needle, missing) in &history.missed {
                if term.contains(&**needle) {
                    excluded.merge(missing);
                }
            }
        }
        QueryPlan {
            term: Arc::from(term),
            excluded,
            epoch: self.epoch,
            blank: Pages::default(),
        }
    }
    pub fn current(&self, query: &QueryPlan) -> bool {
        self.epoch == query.epoch
    }

    /// Scan in the background and publish only completed pages. Concurrent
    /// workers can add proof, but never revive a cleared file or replace
    /// a prior hit by guessing what a cancelled request might have seen.
    pub fn remember(&mut self, query: &QueryPlan) {
        if !self.current(query) {
            return;
        }
        let history = self.history.get_or_insert_with(Default::default);
        history.blank.merge(&query.blank);
        if !query.term.is_empty() && query.term.len() <= QUERY_LIMIT {
            let mut misses = query.excluded;
            if let Some(i) = history.missed.iter().position(|(s, _)| *s == query.term)
                && let Some((_, prior)) = history.missed.remove(i)
            {
                misses.merge(&prior);
            }
            if history.missed.len() == HISTORY {
                history.missed.pop_front();
            }
            history.missed.push_back((query.term.clone(), misses));
        }
        self.make_space(0);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_proven_misses_survive_refinement_cancellation_and_invalidation() {
        let mut cache = TextCache::default();
        let mut q = cache.refine("数学");
        for n in [1, 64, 65, 97, 2048] {
            q.miss(n, false);
        }
        q.miss(60, true);
        cache.remember(&q);
        for term in ["数学", "数学习题", "离散数学", "离散数学练习"] {
            let later = cache.refine(term);
            for page in 1..=MAX_PAGES {
                assert_eq!(
                    later.excludes(page),
                    matches!(page, 1 | 60 | 64 | 65 | 97 | 2048)
                );
            }
        }
        assert!(!cache.refine("数").excludes(1));
        assert!(cache.refine("书").excludes(60));
        let mut sibling = cache.refine("数学");
        sibling.miss(32, false);
        cache.remember(&sibling);
        cache.remember(&q);
        assert!(cache.refine("数学").excludes(32));
        assert!(!cache.refine("数学").excludes(0));
        assert!(!cache.refine("数学").excludes(MAX_PAGES + 1));
        for i in 0..64 {
            cache.remember(&cache.refine(&format!("{} {i}", "k".repeat(4088))));
        }
        assert!(cache.bytes() < 20 << 10);
        assert!(!cache.refine("数学").excludes(1));
        assert!(cache.refine("数学").excludes(60));
        cache.clear();
        cache.remember(&sibling);
        assert!(!cache.refine("数学").excludes(60));
        assert_eq!(cache.bytes(), 0);
    }
}
