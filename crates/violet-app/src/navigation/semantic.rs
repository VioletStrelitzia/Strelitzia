//! Reuse only a matching disk identity, digest and in-memory generation.
//! A cache hit never overrides the navigation worker's paused-root checks.
use super::*;
use std::{collections::VecDeque, sync::Mutex};
pub(super) const LIMIT: usize = 8 << 20;
#[derive(Default, Clone)]
pub(crate) struct Semantics(Arc<Mutex<Entries>>);
#[derive(Default)]
struct Entries {
    items: VecDeque<(Arc<search::Source>, Arc<notes::SemanticIndex>, usize)>,
    bytes: usize,
}
impl Semantics {
    pub(crate) fn bytes(&self) -> usize {
        self.0.lock().map_or(0, |s| s.bytes)
    }
    pub(super) fn resolve(
        &self,
        source: &Arc<search::Source>,
        text: &Rope,
        stop: &Cancel,
    ) -> Option<Arc<notes::SemanticIndex>> {
        if stop.stopped() {
            return None;
        }
        {
            let mut cache = self.0.lock().ok()?;
            if let Some(at) = cache
                .items
                .iter()
                .position(|(key, _, _)| key.path == source.path)
            {
                let item = cache.items.remove(at)?;
                let key = &item.0;
                if key.disk == source.disk
                    && key.hash == source.hash
                    && key.version == source.version
                {
                    let value = item.1.clone();
                    cache.items.push_front(item);
                    return Some(value);
                }
                cache.bytes -= item.2;
            }
        }
        let input: std::borrow::Cow<'_, str> = text.slice(..).into();
        let value = Arc::new(notes::SemanticIndex::build(&input, &|| stop.stopped())?);
        let bytes = value.bytes() + source.path.capacity() + size_of::<search::Source>() + 80;
        if bytes <= LIMIT && !stop.stopped() {
            let mut cache = self.0.lock().ok()?;
            while cache.bytes + bytes > LIMIT || cache.items.len() >= 4096 {
                cache.bytes -= cache.items.pop_back()?.2;
            }
            cache
                .items
                .push_front((source.clone(), value.clone(), bytes));
            cache.bytes += bytes;
        }
        Some(value)
    }
}
#[test]
fn heading_collection_reused_until_the_snapshot_changes() {
    let dir = tempfile::tempdir().unwrap();
    let p = ws::canonicalize(dir.path()).unwrap().join("a.md");
    std::fs::write(&p, "## 一个\n\n## 另一个\n").unwrap();
    let stop = Cancel::default();
    let cache = Semantics::default();
    let read = || {
        let (source, t) = search::local_snapshot(&p, None, 1 << 20).unwrap();
        cache.resolve(&source, &t, &stop).unwrap()
    };
    let first = read();
    assert!(first.heading("一个").is_some());
    assert!(Arc::ptr_eq(&first, &read()));
    assert!(read().heading("另一个").is_some());
    std::fs::write(&p, "# 新\n").unwrap();
    assert!(read().heading("一个").is_none());
    assert!(cache.bytes() < LIMIT);
}
