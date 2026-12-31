//! Window-free state transitions, shared by menu, keyboard, restoration and navigation.
#![forbid(unsafe_code)]
pub mod citation;
pub mod layout;
pub mod residency;

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
pub use violet_core::DocumentVersion;
use violet_core::{Change, Selection, translate};
use violet_reader::Passage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocumentId(pub u64);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ViewId(u64);
impl ViewId {
    /// The token is never serialized. A reopened pane must reject a previous callback.
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}
impl Default for ViewId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskKey {
    pub view: ViewId,
    pub document: DocumentVersion,
    pub request: u64,
}

pub enum NavigationTarget<Location, Place> {
    Default,
    Line(usize),
    Search {
        hit: Box<Location>,
        query: u64,
        view: u64,
    },
    Restore(Box<Place>),
    Reading {
        passage: Passage,
        origin: TaskKey,
    },
}
impl<L, P> From<Option<usize>> for NavigationTarget<L, P> {
    fn from(line: Option<usize>) -> Self {
        line.map_or(Self::Default, Self::Line)
    }
}

#[derive(Debug, Clone)]
pub struct ViewState<Mode, Width> {
    pub chapter: Option<usize>,
    pub path: PathBuf,
    pub sel: Vec<Selection>,
    pub mode: Mode,
    pub anchor: usize,
    pub offset: f32,
    pub x: f64,
    pub wrap: bool,
    pub width: Width,
}
impl<M, W> ViewState<M, W> {
    pub fn new(path: PathBuf, mode: M, width: W, wrap: bool) -> Self {
        Self {
            path,
            mode,
            width,
            wrap,
            chapter: None,
            sel: vec![Selection::at(0)],
            anchor: 0,
            offset: 0.,
            x: 0.,
        }
    }
    pub fn adjust(&mut self, changes: &[Change]) {
        self.anchor = viewport_anchor(self.anchor, changes);
        for s in &mut self.sel {
            s.adjust(changes)
        }
    }
}

/// Left affinity for a visible row. A caret follows inserted bytes, but the
/// first row must not disappear just because text arrived at its start.
pub fn viewport_anchor(at: usize, changes: &[Change]) -> usize {
    let before = changes.partition_point(|c| c.range.start < at);
    translate(at, &changes[..before])
}

#[test]
fn insertion_at_view_start_does_not_scroll_the_excerpt_away() {
    let changes = [Change {
        range: 0..0,
        inserted: 88,
    }];
    assert_eq!(viewport_anchor(0, &changes), 0);
    assert_eq!(translate(0, &changes), 88);
    assert_eq!(viewport_anchor(2, &changes), 90);
}

/// Documents remain in the strip when their workspace goes offline.
pub fn adjacent<T>(
    tabs: &[T],
    mut index: usize,
    forward: bool,
    available: impl Fn(&T) -> bool,
) -> Option<usize> {
    let n = tabs.len();
    if index >= n {
        return None;
    }
    for _ in 1..n {
        index = (index + if forward { 1 } else { n - 1 }) % n;
        if available(&tabs[index]) {
            return Some(index);
        }
    }
    None
}

#[derive(Clone, Copy, Default)]
pub struct Capabilities {
    pub markdown: bool,
    pub editable: bool,
    pub saving: bool,
    pub conflicting: bool,
    pub remote: bool,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertTarget {
    Existing(usize),
    Draft,
    Busy,
}
pub fn citation_target(
    current: usize,
    peer: Option<Capabilities>,
    composing: bool,
) -> InsertTarget {
    if composing {
        return InsertTarget::Busy;
    }
    let Some(peer) = peer.filter(|c| c.markdown && !c.remote) else {
        return InsertTarget::Draft;
    };
    if peer.conflicting || peer.saving {
        return InsertTarget::Busy;
    }
    if peer.editable {
        InsertTarget::Existing(1 - current)
    } else {
        InsertTarget::Draft
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restored_locked_tab_does_not_trap_keyboard() {
        let tabs = [true, false, true];
        assert_eq!(adjacent(&tabs, 0, true, |&v| v), Some(2));
        assert_eq!(adjacent(&tabs, 2, false, |&v| v), Some(0));
        assert_eq!(adjacent(&tabs, 2, true, |_| false), None);
        assert_eq!(adjacent(&[] as &[bool], 0, true, |&v| v), None);
    }
    #[test]
    fn reroute_only_to_an_editable_peer() {
        let mut note = Capabilities {
            editable: true,
            markdown: true,
            ..Default::default()
        };
        assert_eq!(
            citation_target(0, Some(note), false),
            InsertTarget::Existing(1)
        );
        note.conflicting = true;
        assert_eq!(citation_target(1, Some(note), false), InsertTarget::Busy);
        assert_eq!(citation_target(0, None, true), InsertTarget::Busy);
        assert_eq!(citation_target(0, None, false), InsertTarget::Draft);
        let key = TaskKey {
            view: ViewId::new(),
            document: DocumentVersion {
                generation: 7,
                revision: 2,
            },
            request: 9,
        };
        assert_ne!(
            key,
            TaskKey {
                view: ViewId::new(),
                ..key
            }
        );
    }
}
