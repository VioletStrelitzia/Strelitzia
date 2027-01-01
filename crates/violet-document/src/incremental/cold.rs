//! Reclaim expanded inline rows and their now-unreachable link bytes without
//! touching the text, undo log, or any older immutable snapshot.
use super::*;
use std::time::{Duration, Instant};

impl PageRows {
    fn bytes(&self) -> usize {
        size_of::<Page>()
            + size_of::<Self>()
            + self.blocks.len() * size_of::<Row>()
            + self
                .blocks
                .values()
                .map(|r| {
                    r.marks.capacity() * size_of::<Mark>()
                        + r.marks
                            .iter()
                            .filter_map(|m| m.link.as_ref())
                            .map(|s| s.len())
                            .sum::<usize>()
                })
                .sum::<usize>()
            + self.marks.capacity() * size_of::<InlineMark>()
            + self.links.capacity()
            + self.link_ends.capacity() * size_of::<u16>()
    }
    fn sealed(&self, first: usize, t: &Rope, shift: isize) -> Self {
        let mut out = Self::default();
        for i in 0..PAGE {
            let n = first + i;
            if n >= t.len_lines() {
                break;
            }
            if self.paragraphs & (1 << i) == 0 && !self.blocks.contains_key(&(i as u8)) {
                continue;
            }
            let base = t.line_to_byte(n);
            if let Some(row) = self.project(n, base, shift) {
                out.blocks.insert(i as u8, row);
                out.pack(i as u8, base);
            }
        }
        if out.blocks.is_empty() {
            out.blocks = BTreeMap::default();
        }
        out.marks.shrink_to_fit();
        out.links.shrink_to_fit();
        out.link_ends.shrink_to_fit();
        out
    }
}
impl Rows {
    pub(super) fn weight(&self) -> usize {
        self.summed(Rows::weight)
            + self.slice_count() * size_of::<Piece>()
            + self.0.len() * size_of::<PageGroup>()
            + self.pages().map(|p| p.rows.bytes()).sum::<usize>()
    }
}
impl Document {
    pub fn hot_pages(&self) -> usize {
        self.rows.2.len()
    }
    pub fn cold_slice(&self, visible: Range<usize>, cancel: impl Fn() -> bool) -> Option<Self> {
        let md = self.md.as_ref()?;
        let start = Instant::now();
        let mut next = None;
        let mut saved = 0;
        let mut changed = 0;
        for &i in self.rows.2.iter() {
            let g = i / GROUP_PAGES;
            let group = &self.rows.0[&g];
            let page = &group.pages[&i];
            if cancel() {
                return None;
            }
            if changed >= 4 || changed != 0 && start.elapsed() >= Duration::from_millis(1) {
                break;
            }
            let first = i * PAGE;
            if !visible.is_empty() && first < visible.end && first + PAGE > visible.start {
                continue;
            }
            let rows = page.rows.sealed(first, &md.text, group.shift + page.shift);
            let doc = next.get_or_insert_with(|| self.share_markdown());
            let target = Arc::make_mut(&mut doc.rows.0.get_mut(&g).unwrap().pages)
                .get_mut(&i)
                .unwrap();
            saved += page.rows.bytes().saturating_sub(rows.bytes());
            target.hot = false;
            target.shift = -group.shift;
            target.rows = Arc::new(rows);
            Arc::make_mut(&mut doc.rows.2).remove(&i);
            changed += 1;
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
