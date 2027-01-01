//! Repack page-local coordinates without touching text, undo or earlier snapshots.
use super::*;
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

impl PageRows {
    fn bytes(&self) -> usize {
        let data = self
            .blocks
            .values()
            .map(|r| {
                let bytes = r
                    .marks
                    .iter()
                    .map(|m| {
                        let media = match &m.media {
                            Some(Media::Formula(v, _) | Media::Image(v)) => v.capacity(),
                            _ => 0,
                        };
                        media + m.link.as_ref().map_or(0, |s| s.len())
                    })
                    .sum::<usize>();
                bytes + r.marks.capacity() * size_of::<Mark>()
            })
            .sum::<usize>();
        size_of::<Page>()
            + size_of::<Self>()
            + data
            + self.styles.is_some() as usize * size_of::<[Style; PAGE]>()
            + self.blocks.len() * size_of::<Row>()
            + self.marks.capacity() * size_of::<InlineMark>()
            + self.links.capacity()
            + self.link_ends.capacity() * size_of::<u16>()
    }
    fn sealed(&self, first: usize, t: &Rope, shift: isize, view: &View<'_>) -> Self {
        let mut out = Self::default();
        let live = first.max(view.local.start)..(first + PAGE).min(view.local.end);
        for n in live {
            let i = (n - first) as u8;
            if self.packed & (1 << i) == 0 && !self.blocks.contains_key(&i) {
                continue;
            }
            let base = t
                .line_to_byte(view.logical(n))
                .saturating_add_signed(-view.delta);
            if let Some(row) = self.project(n, base, shift) {
                out.blocks.insert(i, row);
                out.pack(i, base);
            }
        }
        out.shrink();
        out
    }
    pub(super) fn shrink(&mut self) {
        if self.blocks.is_empty() {
            self.blocks = BTreeMap::new()
        }
        for row in self.blocks.values_mut() {
            row.marks.shrink_to_fit()
        }
        self.marks.shrink_to_fit();
        self.links.shrink_to_fit();
        self.link_ends.shrink_to_fit();
    }
}

// A splice can retain two adjacent pieces of the same physical page.
// Repacking uses only its live interval and detaches that piece by COW.
struct View<'a> {
    rows: &'a Rows,
    index: usize,
    local: Range<usize>,
    start: usize,
    delta: isize,
}
impl View<'_> {
    fn logical(&self, n: usize) -> usize {
        self.start + (n - self.local.start)
    }
    fn pages(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows
            .2
            .range(self.local.start / PAGE..self.local.end.div_ceil(PAGE))
            .copied()
    }
}
impl Rows {
    fn views(&self, total: usize) -> impl Iterator<Item = View<'_>> {
        let pieces = self.1.as_deref();
        (0..pieces.map_or(1, Vec::len)).map(move |index| {
            if let Some(p) = pieces {
                let piece = &p[index];
                let end = p.get(index + 1).map_or(total, |next| next.start);
                View {
                    rows: &piece.rows,
                    index,
                    start: piece.start,
                    delta: piece.delta,
                    local: piece.origin..piece.local(end),
                }
            } else {
                View {
                    rows: self,
                    index,
                    start: 0,
                    delta: 0,
                    local: 0..total,
                }
            }
        })
    }
    fn view_mut(&mut self, index: usize) -> &mut Self {
        if self.1.is_none() {
            return self;
        }
        Arc::make_mut(&mut Arc::make_mut(self.1.as_mut().unwrap())[index].rows)
    }
    pub(super) fn weight(&self) -> usize {
        if let Some(pieces) = &self.1 {
            let mut bases = HashSet::new();
            let mut pages = HashSet::new();
            let mut groups = HashSet::new();
            let mut used = pieces.capacity() * size_of::<Piece>();
            for view in pieces.iter() {
                if !bases.insert(Arc::as_ptr(&view.rows)) {
                    continue;
                }
                used += view.rows.0.len() * size_of::<PageGroup>();
                for g in view.rows.0.values() {
                    if !groups.insert(Arc::as_ptr(&g.pages)) {
                        continue;
                    }
                    for page in g.pages.values() {
                        if pages.insert(Arc::as_ptr(&page.rows)) {
                            used += page.rows.bytes()
                        }
                    }
                }
            }
            return used;
        }
        self.0.len() * size_of::<PageGroup>() + self.pages().map(|p| p.rows.bytes()).sum::<usize>()
    }
}
impl Document {
    pub fn hot_pages(&self) -> usize {
        if self.rows.1.is_none() {
            return self.rows.2.len();
        }
        self.md.as_ref().map_or(0, |md| {
            self.rows
                .views(md.text.len_lines())
                .map(|v| v.pages().count())
                .sum()
        })
    }
    pub fn cold_slice(&self, visible: Range<usize>, cancel: impl Fn() -> bool) -> Option<Self> {
        let md = self.md.as_ref()?;
        let start = Instant::now();
        let mut next = None;
        let mut saved = 0;
        let mut changed = 0;
        'pieces: for view in self.rows.views(md.text.len_lines()) {
            for i in view.pages() {
                if cancel() {
                    return None;
                }
                if changed >= 4 || changed != 0 && start.elapsed() >= Duration::from_millis(1) {
                    break 'pieces;
                }
                let first = i * PAGE;
                if !visible.is_empty()
                    && view.logical(first.max(view.local.start)) < visible.end
                    && view.logical((first + PAGE).min(view.local.end)) > visible.start
                {
                    continue;
                }
                let g = i / GROUP_PAGES;
                let group = &view.rows.0[&g];
                let page = &group.pages[&i];
                let rows = page
                    .rows
                    .sealed(first, &md.text, group.shift + page.shift, &view);
                let doc = next.get_or_insert_with(|| self.share_markdown());
                let store = doc.rows.view_mut(view.index);
                let target = Arc::make_mut(&mut store.0.get_mut(&g).unwrap().pages)
                    .get_mut(&i)
                    .unwrap();
                saved += page.rows.bytes().saturating_sub(rows.bytes());
                target.hot = false;
                target.shift = -group.shift;
                target.rows = Arc::new(rows);
                Arc::make_mut(&mut store.2).remove(&i);
                changed += 1;
            }
        }
        if cancel() {
            return None;
        }
        let mut doc = next?;
        doc.md.as_mut()?.stats = ParseStats {
            compacted_bytes: saved,
            rebuilt_pages: changed,
            reused_pages: self.rows.page_count().saturating_sub(changed),
            ..Default::default()
        };
        Some(doc)
    }
}
