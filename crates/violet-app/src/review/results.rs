//! Filenames use their own list above content rows. Selection follows the
//! chosen result even when another batch arrives above the current text row.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Selected {
    Name(usize),
    Text(usize),
}
#[derive(Clone, Copy)]
pub enum Row {
    File(usize),
    Hit(usize),
}

#[derive(Default)]
pub struct Review {
    pub query: Query,
    pub navigation: Option<navigation::Request>,
    pub folder: Option<PathBuf>,
    pub paths: PathCache,
    pub semantics: navigation::Semantics,
    pub hits: Vec<SearchHit>,
    pub rows: Vec<Row>,
    pub names: Vec<NameHit>,
    pub target: SearchTarget,
    // A symbol-reference lookup temporarily targets text only.
    pub preferred_target: SearchTarget,
    pub skipped: usize,
    selection: Option<Selected>,
    pub checked: usize,
    pub groups: usize,
    pub scroll: UniformListScrollHandle,
    pub busy: bool,
    pub applying: bool,
    pub note: String,
    pub followed: Option<Version>,
    pub show_filters: bool,
    pub case_override: Option<bool>,
    pub ready: bool,
    pub token: Cancel,
    pub id: u64,
}
impl Review {
    pub fn clear(&mut self) {
        self.token.stop();
        self.token = Cancel::default();
        self.id += 1;
        self.busy = false;
        self.applying = false;
        self.ready = false;
        self.navigation = None;
        self.selection = None;
        self.names.clear();
        self.skipped = 0;
        self.followed = None;
        self.checked = 0;
        self.groups = 0;
        self.note.clear();
        self.hits.clear();
        self.rows.clear();
        self.scroll = Default::default();
    }
    pub(super) fn add(&mut self, hits: Vec<SearchHit>) {
        for hit in hits {
            let n = self.hits.len();
            if self
                .hits
                .last()
                .is_none_or(|h| h.location.source.path != hit.location.source.path)
            {
                self.rows.push(Row::File(n));
                self.groups += 1;
            }
            self.checked += usize::from(hit.checked);
            self.rows.push(Row::Hit(n));
            self.hits.push(hit);
        }
    }
    pub fn toggle(&mut self, index: Option<usize>, file: bool) {
        if self.applying {
            return;
        }
        let Some(hit) = index.and_then(|i| self.hits.get(i)) else {
            let on = self.checked == 0;
            for hit in &mut self.hits {
                hit.checked = on && hit.replacement.is_some();
            }
            self.recount();
            return;
        };
        let path = hit.location.source.path.clone();
        if file {
            let on = !self
                .hits
                .iter()
                .any(|h| h.location.source.path == path && h.checked);
            for hit in self
                .hits
                .iter_mut()
                .filter(|h| h.location.source.path == path)
            {
                hit.checked = on && hit.replacement.is_some();
            }
        } else if hit.replacement.is_some() {
            let h = &mut self.hits[index.unwrap()];
            h.checked = !h.checked;
        }
        self.recount();
    }
    fn recount(&mut self) {
        self.checked = self.hits.iter().filter(|h| h.checked).count();
    }
    pub(crate) fn group_hits(&self) -> &[SearchHit] {
        let Selected::Text(i) = self.selected() else {
            return &[];
        };
        let Some(hit) = self.hits.get(i) else {
            return &[];
        };
        let path = &hit.location.source.path;
        // File groups are contiguous, and ordered by original byte offset.
        let start = self.hits[..i].partition_point(|h| &h.location.source.path != path);
        let end = i + self.hits[i..].partition_point(|h| &h.location.source.path == path);
        &self.hits[start..end]
    }
    pub fn can_apply(&self) -> bool {
        self.ready && !self.busy && !self.applying && self.checked > 0
    }

    pub fn selected(&self) -> Selected {
        self.selection.unwrap_or({
            if self.names.is_empty() {
                Selected::Text(0)
            } else {
                Selected::Name(0)
            }
        })
    }
    pub(super) fn select(&mut self, selection: Selected) {
        self.selection = Some(selection);
    }
    pub(super) fn show_selected(&self) {
        let row = match self.selected() {
            Selected::Name(i) => i,
            Selected::Text(i) => {
                self.names.len()
                    + self.rows.partition_point(|row| match row {
                        Row::Hit(n) => *n < i,
                        Row::File(n) => *n <= i,
                    })
            }
        };
        self.scroll.scroll_to_item(row, ScrollStrategy::Nearest)
    }
    pub fn cycle(&mut self, down: bool) {
        let names = self.names.len();
        let n = names + self.hits.len();
        if n == 0 {
            return;
        }
        let prev = match self.selected() {
            Selected::Name(i) => i,
            Selected::Text(i) => names + i,
        };
        let next = (prev + if down { 1 } else { n - 1 }) % n;
        self.select(if next < names {
            Selected::Name(next)
        } else {
            Selected::Text(next - names)
        });
        self.show_selected();
    }
}
