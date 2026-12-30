//! Immutable timeline snapshots. A validated string edit leaves record order,
//! roles and links intact. Offsets in an edited snapshot are evaluated by page.
use super::Event;
use std::{
    ops::Index,
    sync::{Arc, OnceLock},
};

const PAGE: usize = 256;
const MAX_CHANGES: usize = 12;

#[derive(Default, Clone, Debug)]
pub struct Events {
    base: Arc<Vec<Event>>,
    shifted: Option<Arc<Offsets>>,
}
#[derive(Debug)]
struct Offsets {
    first: usize,
    // Coordinates refer to the document immediately before each change.
    changes: Vec<(u32, i32)>,
    pages: Vec<OnceLock<Box<[Event]>>>,
}
impl Offsets {
    fn adjust(&self, event: &mut Event) {
        for &(end, delta) in &self.changes {
            // A change has already been range checked against a <= 256 MiB
            // document, including inherited references to earlier records.
            event.shift(end, delta).expect("validated source offset");
        }
    }
}

impl Events {
    pub(super) fn with_capacity(count: usize) -> Self {
        Self {
            base: Arc::new(Vec::with_capacity(count)),
            shifted: None,
        }
    }
    pub(super) fn building(&mut self) -> &mut Vec<Event> {
        debug_assert!(self.shifted.is_none());
        Arc::get_mut(&mut self.base).expect("unpublished event builder")
    }
    pub fn len(&self) -> usize {
        self.base.len()
    }
    pub fn is_empty(&self) -> bool {
        self.base.is_empty()
    }
    pub fn last(&self) -> Option<&Event> {
        self.get(self.len().checked_sub(1)?)
    }
    pub fn get(&self, i: usize) -> Option<&Event> {
        let e = self.base.get(i)?;
        let Some(shifted) = &self.shifted else {
            return Some(e);
        };
        if i < shifted.first {
            return Some(e);
        }
        let page = i / PAGE;
        let start = page * PAGE;
        let entries = shifted.pages[page].get_or_init(|| {
            let mut batch = self.base[start..self.len().min(start + PAGE)].to_vec();
            for event in batch.iter_mut().skip(shifted.first.saturating_sub(start)) {
                shifted.adjust(event)
            }
            batch.into_boxed_slice()
        });
        entries.get(i - start)
    }
    pub fn iter(&self) -> Iter<'_> {
        Iter {
            events: self,
            ids: 0..self.len(),
        }
    }
    pub(super) fn partition_point(&self, predicate: impl Fn(&Event) -> bool) -> usize {
        let Some(s) = &self.shifted else {
            return self.base.partition_point(predicate);
        };
        // Binary search should not materialize pages far from the viewport.
        self.base.partition_point(|raw| {
            let mut event = raw.clone();
            s.adjust(&mut event);
            predicate(&event)
        })
    }
    pub(super) fn moved(
        &self,
        first: usize,
        end: u32,
        delta: i32,
        stop: &impl Fn() -> bool,
    ) -> Option<Self> {
        if delta == 0 {
            return Some(self.clone());
        }
        let mut changes = vec![];
        let mut start = first;
        let mut base = self.base.clone();
        if let Some(s) = &self.shifted {
            if s.changes.len() >= MAX_CHANGES {
                let mut data = Vec::with_capacity(self.len());
                for i in 0..self.len() {
                    if i % PAGE == 0 && stop() {
                        return None;
                    }
                    data.push(self[i].clone());
                }
                base = Arc::new(data);
            } else {
                start = start.min(s.first);
                changes.clone_from(&s.changes);
            }
        }
        changes.push((end, delta));
        let pages = (0..base.len().div_ceil(PAGE))
            .map(|_| OnceLock::new())
            .collect();
        Some(Self {
            base,
            shifted: Some(Arc::new(Offsets {
                first: start,
                changes,
                pages,
            })),
        })
    }
    pub fn storage_bytes(&self) -> usize {
        self.base.capacity() * size_of::<Event>()
            + self.shifted.as_ref().map_or(0, |s| {
                s.changes.capacity() * size_of::<(u32, i32)>()
                    + s.pages.capacity() * size_of::<OnceLock<Box<[Event]>>>()
                    + s.pages
                        .iter()
                        .filter_map(OnceLock::get)
                        .map(|p| p.len() * size_of::<Event>())
                        .sum::<usize>()
            })
    }
}
impl PartialEq for Events {
    fn eq(&self, o: &Self) -> bool {
        self.iter().eq(o)
    }
}
impl Eq for Events {}
impl Index<usize> for Events {
    type Output = Event;
    fn index(&self, index: usize) -> &Event {
        self.get(index).expect("event index")
    }
}
#[derive(Clone)]
pub struct Iter<'a> {
    events: &'a Events,
    ids: std::ops::Range<usize>,
}
impl<'a> Iterator for Iter<'a> {
    type Item = &'a Event;
    fn next(&mut self) -> Option<Self::Item> {
        self.events.get(self.ids.next()?)
    }
    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        self.events.get(self.ids.nth(n)?)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.ids.size_hint()
    }
}
impl DoubleEndedIterator for Iter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.events.get(self.ids.next_back()?)
    }
}
impl ExactSizeIterator for Iter<'_> {}
impl<'a> IntoIterator for &'a Events {
    type Item = &'a Event;
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}
