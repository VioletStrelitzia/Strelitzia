//! Byte- and count-capped second-chance cache for disposable render data.
//! Hits set one bit. Only pressure advances the hand. Callers use cheap
//! keys (Arc for a large key) and own the release of external resources.
use std::{
    borrow::Borrow,
    collections::{HashMap, VecDeque},
    hash::Hash,
};

pub struct ClockCache<K, V> {
    entries: HashMap<K, Entry<V>>,
    hand: VecDeque<K>,
    bytes: usize,
    limit: usize,
    count: usize,
}
struct Entry<V> {
    value: V,
    cost: usize,
    visited: bool,
}

impl<K: Eq + Hash + Clone, V> ClockCache<K, V> {
    pub fn new(limit: usize, count: usize) -> Self {
        Self {
            entries: HashMap::new(),
            hand: VecDeque::new(),
            bytes: 0,
            limit,
            count,
        }
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    pub fn get<Q: Hash + Eq + ?Sized>(&mut self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let e = self.entries.get_mut(key)?;
        e.visited = true;
        Some(&e.value)
    }
    /// Measurement and speculative reads do not count as user demand.
    pub fn peek<Q: Hash + Eq + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        self.entries.get(key).map(|e| &e.value)
    }
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(k, e)| (k, &e.value))
    }
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        self.entries.retain(|k, e| {
            if keep(k, &e.value) {
                return true;
            }
            self.bytes -= e.cost;
            false
        });
        self.hand.retain(|k| self.entries.contains_key(k));
    }
    /// Already admitted and oversize payloads never displace other entries.
    /// A full pass clears every visited bit so an all-hot ring also terminates.
    pub fn insert(&mut self, key: K, value: V, cost: usize, mut evicted: impl FnMut(V)) -> bool {
        if self.count == 0 || cost > self.limit || self.entries.contains_key(&key) {
            return false;
        }
        while self.bytes > self.limit - cost || self.entries.len() >= self.count {
            let victim = self.hand.pop_front().expect("missing clock position");
            let e = self.entries.get_mut(&victim).expect("stale clock position");
            if std::mem::take(&mut e.visited) {
                self.hand.push_back(victim);
            } else {
                self.bytes -= e.cost;
                evicted(self.entries.remove(&victim).unwrap().value);
            }
        }
        self.bytes += cost;
        self.hand.push_back(key.clone());
        self.entries.insert(
            key,
            Entry {
                value,
                cost,
                visited: false,
            },
        );
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    #[test]
    fn pressure_spares_revisited_assets_without_pinning_or_double_releasing() {
        let mut c = ClockCache::new(10, 3);
        let mut dropped = Vec::new();
        let mut release = |v| dropped.push(v);
        for key in ["a", "b", "c"] {
            assert!(c.insert(Arc::from(key), key, 3, &mut release));
        }
        assert_eq!(c.peek("b"), Some(&"b"));
        assert_eq!(c.get("a"), Some(&"a"));
        assert!(c.insert(Arc::<str>::from("d"), "d", 4, &mut release));
        assert!(!c.insert(Arc::from("a"), "bad", 4, &mut release));
        assert!(!c.insert(Arc::from("large"), "large", 11, &mut release));
        assert_eq!(c.bytes(), 10);
        for k in ["a", "c", "d"] {
            assert_eq!(c.get(k), Some(&k));
        }
        assert!(c.insert(Arc::from("all"), "all", 10, &mut release));
        assert_eq!(dropped, ["b", "c", "a", "d"]);
        c.retain(|_, _| false);
        assert_eq!(c.bytes(), 0);
        assert!(c.hand.is_empty());
        for n in 0..10 {
            assert!(c.insert(Arc::from(n.to_string()), "failure", 0, drop));
        }
        assert_eq!(c.iter().count(), 3);
    }
    #[test]
    fn oversized_or_disabled_work_never_allocates_the_ring() {
        for (limit, items, cost) in [(0, 10, 1), (99, 0, 0), (usize::MAX - 1, 10, usize::MAX)] {
            let mut c = ClockCache::new(limit, items);
            assert!(!c.insert(1, 1, cost, drop));
            assert_eq!(c.bytes(), 0);
            assert_eq!(c.hand.capacity(), 0);
        }
    }
}
