//! Per-pane caches. Coordinates and selections live only in the current frame.
use super::*;
use std::{collections::VecDeque, rc::Rc, sync::Arc};

const PROJECTION_SLOTS: usize = 192;
const LAYOUT_SLOTS: usize = 512;
const BUDGET: usize = 4 << 20;

struct Projected {
    line: usize,
    line_start: usize,
    col: usize,
    active: Option<usize>,
    content: Arc<Projection>,
    bytes: usize,
}

struct Layout {
    content: Arc<Projection>,
    style: TextStyle,
    line: Rc<RowLayout>,
    bytes: usize,
}

// Two different documents typically use the very same line numbers. Keep a
// small history of the visible runs displaced on a tab switch. Never keep the
// old document's projection, source offsets, link destinations or bitmaps here.
struct RecentRow {
    slot: usize,
    text: Box<str>,
    runs: Box<[(usize, Ink)]>,
    bold: bool,
    quote: bool,
    style: TextStyle,
    line: Rc<RowLayout>,
    bytes: usize,
}

#[derive(Default)]
struct RecentLayouts {
    rows: VecDeque<RecentRow>,
    bytes: usize,
}

impl RecentLayouts {
    fn remember(&mut self, slot: usize, old: Layout) {
        let p = &old.content;
        // The estimate already includes the full projection, which is
        // larger than the saved visible text and run boundaries.
        while self.rows.len() >= LAYOUT_SLOTS / 2 || self.bytes + old.bytes > BUDGET / 4 {
            let Some(removed) = self.rows.pop_front() else {
                return;
            };
            self.bytes -= removed.bytes;
        }
        self.bytes += old.bytes;
        self.rows.push_back(RecentRow {
            slot,
            style: old.style,
            bytes: old.bytes,
            line: old.line,
            text: p.text.as_str().into(),
            runs: p
                .parts
                .iter()
                .map(|part| (part.visible.end, part.ink))
                .collect(),
            bold: p.row.header || p.row.heading > 0,
            quote: p.row.quote,
        });
    }

    fn take(
        &mut self,
        slot: usize,
        p: &Projection,
        style: TextStyle,
        images: &[PlacedImage],
    ) -> Option<Rc<RowLayout>> {
        let i = self.rows.iter().rposition(|row| {
            row.slot == slot
                && row.style == style
                && row.bold == (p.row.header || p.row.heading > 0)
                && row.quote == p.row.quote
                && *row.text == p.text
                && row
                    .runs
                    .iter()
                    .copied()
                    .eq(p.parts.iter().map(|part| (part.visible.end, part.ink)))
                && row.line.fits_images(images)
        })?;
        let row = self.rows.remove(i)?;
        self.bytes -= row.bytes;
        Some(row.line)
    }
}

#[test]
fn tab_history_is_bounded_by_both_count_and_bytes() {
    let mut recent = RecentLayouts::default();
    let style = TextStyle {
        size: 16.,
        height: 24.,
        available: 600.,
        mono: false,
        wrap: true,
        cell: false,
    };
    let projection = Arc::new(Projection::default());
    let item = |bytes| Layout {
        content: projection.clone(),
        line: Rc::new(RowLayout::new(
            inline::Shaping::Native(WrappedLine::default()),
            px(style.height),
            Box::default(),
        )),
        style,
        bytes,
    };
    for slot in 0..LAYOUT_SLOTS {
        recent.remember(slot, item(512));
    }
    assert_eq!(recent.rows.len(), LAYOUT_SLOTS / 2);
    assert!(recent.take(0, &projection, style, &[]).is_none());
    assert!(
        recent
            .take(LAYOUT_SLOTS - 1, &projection, style, &[])
            .is_some()
    );
    assert_eq!(recent.bytes, (LAYOUT_SLOTS / 2 - 1) * 512);
    for slot in 0..12 {
        recent.remember(slot, item(BUDGET / 16));
    }
    assert_eq!(recent.rows.len(), 4);
    assert_eq!(recent.bytes, BUDGET / 4);
    assert_eq!(Arc::strong_count(&projection), 1);
}

impl Viewport {
    /// Admit a parsed replacement whose source line identities did not move.
    /// Never advance an unrelated epoch, a skipped edit or an IME preview.
    pub fn accept_local_parse(&mut self, revision: u64, parsed: u64, dirty: Range<usize>) {
        let cache = &mut self.cache;
        let Some((old, stamp, mode)) = cache.epoch else {
            return;
        };
        if stamp != parsed
            || parsed == 0
            || dirty.is_empty()
            || cache.preedit_start.is_some()
            || (old != revision && old.wrapping_add(1) != revision)
        {
            return;
        }
        // Iterate over the smaller of the dirty interval and the slot ring.
        if dirty.len() < PROJECTION_SLOTS {
            for n in dirty {
                cache.invalidate_row(n);
            }
        } else {
            for slot in &mut cache.projections {
                if slot.as_ref().is_some_and(|p| dirty.contains(&p.line))
                    && let Some(old) = slot.take()
                {
                    cache.projected_bytes -= old.bytes;
                }
            }
        }
        cache.epoch = Some((revision, parsed + 1, mode));
    }

    pub fn projected_rows(&self) -> usize {
        self.cache.projected
    }

    pub fn layout_bytes(&self) -> usize {
        self.cache.layout_bytes
            + self.cache.projected_bytes
            + self.cache.recent.as_ref().map_or(0, |r| r.bytes)
            + self.cache.projections.capacity() * size_of::<Option<Projected>>()
            + self.cache.layouts.capacity() * size_of::<Option<Layout>>()
            + self.heights.known.capacity() * size_of::<(usize, f32)>()
            + self.heights.delta.capacity() * size_of::<(usize, f64)>()
            + self.visible.capacity() * size_of::<Visible>()
            + self.grid_bytes()
            + self.data.as_ref().map_or(0, |v| v.layout_bytes())
    }
    /// Transfer only shaped glyphs and verified numeric column widths.
    /// Never transfer a projection, link target, source anchor or hit map.
    pub fn reuse_layouts(&mut self, previous: &mut Self) {
        if previous.data.is_some() {
            return;
        }
        self.reuse_widths(previous);
        if previous.cache.layout_bytes > BUDGET / 16 {
            self.cache.metrics = previous.cache.metrics.take();
            return;
        }
        let mut recent = previous.cache.recent.take().unwrap_or_default();
        let mut layouts = std::mem::take(&mut previous.cache.layouts);
        for (slot, entry) in layouts.iter_mut().enumerate() {
            if let Some(old) = entry.take() {
                recent.remember(slot, old);
            }
        }
        previous.cache.layout_bytes = 0;
        self.cache = LayoutCache {
            metrics: previous.cache.metrics.take(),
            layouts,
            recent: Some(recent),
            ..Default::default()
        };
    }
}

#[derive(Default)]
pub(super) struct LayoutCache {
    projections: Vec<Option<Projected>>,
    layouts: Vec<Option<Layout>>,
    recent: Option<Box<RecentLayouts>>,
    epoch: Option<(u64, u64, Mode)>,
    preedit_start: Option<usize>,
    metrics: Option<(Fonts, Theme, f32)>,
    projected_bytes: usize,
    layout_bytes: usize,
    pub shaped: usize,
    projected: usize,
    timed: bool,
    pub layout_time: std::time::Duration,
}

impl LayoutCache {
    fn invalidate_row(&mut self, n: usize) {
        if let Some(slot) = self.projections.get_mut(n % PROJECTION_SLOTS)
            && slot.as_ref().is_some_and(|prior| prior.line == n)
            && let Some(old) = slot.take()
        {
            self.projected_bytes -= old.bytes;
        }
    }

    pub fn begin(&mut self, page: &Page<'_>, scale: f32) -> bool {
        self.shaped = 0;
        self.projected = 0;
        static TIMED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        self.timed = *TIMED.get_or_init(|| std::env::var_os("VIOLET_INTERACTION_TRACE").is_some());
        self.layout_time = std::time::Duration::ZERO;
        self.preedit_start = page
            .marked
            .as_ref()
            .map(|range| page.text.byte_to_line(range.start));
        let epoch = (page.revision, page.parsed, page.mode);
        if self.epoch != Some(epoch) {
            if let Some((revision, parsed, mode)) = self.epoch
                && page.revision == revision.wrapping_add(1)
                && parsed == page.parsed
                && mode == page.mode
                && page.marked.is_none()
                && let Some(dirty) = page.pending.dirty_rows()
            {
                for n in dirty {
                    self.invalidate_row(n);
                }
            } else {
                self.projections.clear();
                self.projected_bytes = 0;
            }
            self.epoch = Some(epoch);
        }
        if self.metrics.as_ref().is_some_and(|(fonts, theme, s)| {
            fonts == page.fonts && *theme == page.theme && *s == scale
        }) {
            return false;
        }
        self.metrics = Some((page.fonts.clone(), page.theme, scale));
        self.recent = None;
        self.layouts.clear();
        self.layout_bytes = 0;
        true
    }

    pub fn project(
        &mut self,
        page: &Page<'_>,
        n: usize,
        start: usize,
        active: Option<usize>,
        cur: usize,
        col: usize,
    ) -> Arc<Projection> {
        let mut build = || {
            self.projected += 1;
            Arc::new(
                page.doc
                    .project(page.text, n, page.mode, active, col, page.pending),
            )
        };
        let grouped = page.doc.grouped(n, page.pending);
        // A group can span the edit even when this particular line did not move.
        let single = page.pending.single_line();
        if (grouped && (self.preedit_start.is_some() || page.pending.dirty_rows().is_some()))
            || self
                .preedit_start
                .is_some_and(|first| n == first || (n > first && single.is_none()))
        {
            return build();
        }
        let key = active.filter(|_| n == cur || grouped);
        self.projections.resize_with(PROJECTION_SLOTS, || None);
        let slot = &mut self.projections[n % PROJECTION_SLOTS];
        if let Some(p) = slot
            && p.line == n
            && p.col == col
            && p.active == key
        {
            if p.line_start != start {
                let window_start = start + (p.content.start - p.line_start);
                Arc::make_mut(&mut p.content).relocate(window_start);
                p.line_start = start;
            }
            return p.content.clone();
        }
        let content = build();
        let bytes = content.estimated_bytes();
        if bytes <= BUDGET / 4 {
            if let Some(old) = slot.take() {
                self.projected_bytes -= old.bytes;
            }
            if self.projected_bytes + bytes > BUDGET {
                self.projections.fill_with(|| None);
                self.projected_bytes = 0;
            }
            self.projected_bytes += bytes;
            self.projections[n % PROJECTION_SLOTS] = Some(Projected {
                line: n,
                line_start: start,
                col,
                active: key,
                content: content.clone(),
                bytes,
            });
        }
        content
    }

    pub fn layout(
        &mut self,
        n: usize,
        fragment: usize,
        p: &Arc<Projection>,
        style: TextStyle,
        images: &[PlacedImage],
        build: impl FnOnce(Option<(&Projection, &RowLayout)>) -> Option<RowLayout>,
    ) -> Option<Rc<RowLayout>> {
        // A newly activated document may paint once before its parser has
        // finished. Avoid replacing the previous formatted rows on that pass.
        let offset = if matches!(self.epoch, Some((_, 0, Mode::Live | Mode::Reading))) {
            LAYOUT_SLOTS / 2
        } else {
            0
        };
        let index = (n.wrapping_mul(17) + fragment + offset) % LAYOUT_SLOTS;
        self.layouts.resize_with(LAYOUT_SLOTS, || None);
        let matches = |l: &Layout| {
            l.style == style
                && (Arc::ptr_eq(&l.content, p) || l.content.same_runs(p))
                && l.line.fits_images(images)
        };
        if let Some(l) = &self.layouts[index]
            && matches(l)
        {
            return Some(l.line.clone());
        }
        // Repeated labels in neighbouring table rows have the same shaping
        // inputs. Reuse only glyphs, keeping this cell's source and hit map.
        let other = (index + LAYOUT_SLOTS - 17) % LAYOUT_SLOTS;
        let line = if style.cell
            && let Some(previous) = &self.layouts[other]
            && matches(previous)
        {
            previous.line.clone()
        } else if let Some(line) = self
            .recent
            .as_mut()
            .and_then(|r| r.take(index, p, style, images))
        {
            line
        } else {
            self.shaped += 1;
            let prior = self.layouts[index]
                .as_ref()
                .filter(|v| {
                    v.style == style
                        && v.content.start == p.start
                        && images.is_empty()
                        && v.line.fits_images(&[])
                })
                .map(|v| (&*v.content, &*v.line));
            let start = self.timed.then(std::time::Instant::now);
            let layout = build(prior);
            if let Some(start) = start {
                self.layout_time += start.elapsed();
            }
            Rc::new(layout?)
        };
        let slot = &mut self.layouts[index];
        let bytes = p.estimated_bytes()
            + line.extra_bytes()
            + 256
            + line
                .unwrapped_layout
                .runs
                .iter()
                .map(|r| 128 + r.glyphs.len() * 40)
                .sum::<usize>();
        if bytes <= BUDGET / 4 {
            if let Some(old) = slot.take() {
                self.layout_bytes -= old.bytes;
            }
            if self
                .recent
                .as_ref()
                .is_some_and(|r| self.layout_bytes + bytes + r.bytes > BUDGET)
            {
                self.recent = None;
            }
            if self.layout_bytes + bytes > BUDGET {
                self.layouts.fill_with(|| None);
                self.layout_bytes = 0;
            }
            self.layout_bytes += bytes;
            self.layouts[index] = Some(Layout {
                content: p.clone(),
                style,
                line: line.clone(),
                bytes,
            });
        }
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet_core::Change;
    use violet_document::{Fallback, Pending};

    fn page<'a>(
        text: &'a Rope,
        doc: &'a Document,
        pending: &'a Pending,
        fonts: &'a Fonts,
    ) -> Page<'a> {
        Page {
            annotations: &[],
            first_line: 0,
            revision: 1,
            parsed: 1,
            text,
            doc,
            pending,
            mode: Mode::Reading,
            path: Path::new("sample.md"),
            selections: &[],
            selecting: false,
            focus: true,
            theme: Theme::load(true),
            fonts,
            marked: None,
            highlight: None,
        }
    }

    fn collect(cache: &mut LayoutCache, p: &Page<'_>) -> Vec<Arc<Projection>> {
        cache.begin(p, 1.);
        (0..p.text.len_lines())
            .map(|n| cache.project(p, n, p.text.line_to_byte(n), None, 0, 0))
            .collect()
    }

    #[test]
    fn local_replacement_keeps_unrelated_rows_and_rebases_their_hit_maps() {
        let fonts = Fonts::new(&Default::default(), &[]);
        let empty = Pending::default();
        for paint_pending in [false, true] {
            for (middle, insert) in [
                ("## 记号", " *x*"),
                ("**注**", "与 $y$"),
                ("> 引用", "🪶"),
                ("|甲|乙|\n|--|--|\n|三|四|", "条"),
            ] {
                let raw = format!(
                    "# 头部\n\n{middle}\n\n后面的 [链接](next.md) 与 $P(x,y)$。\n\n|a|b|\n|--|--|\n|[a](b)|**乙**|\n"
                );
                let mut text = Rope::from_str(&raw);
                let mut view = Viewport::default();
                let doc = Document::markdown(&text, || false);
                let initial = collect(&mut view.cache, &page(&text, &doc, &empty, &fonts));
                let at = raw.find(middle).unwrap() + middle.trim_end_matches('|').len();
                let mut pending = Pending::default();
                text.insert(text.byte_to_char(at), insert);
                pending.record(
                    &text,
                    initial.len(),
                    &[Change {
                        range: at..at,
                        inserted: insert.len(),
                    }],
                );
                let update = doc.update_markdown(&text, &pending, || false);
                assert_eq!(update.delta.stats.fallback_reason, Fallback::None);
                if paint_pending {
                    let mut p = page(&text, &doc, &pending, &fonts);
                    p.revision += 1;
                    collect(&mut view.cache, &p);
                }
                let dirty = update.delta.changed;
                assert_eq!(dirty, update.delta.previous);
                view.accept_local_parse(2, 1, dirty.clone());
                let mut p = page(&text, &update.document, &empty, &fonts);
                p.revision = 2;
                p.parsed = 2;
                let after = collect(&mut view.cache, &p);
                assert_eq!(view.projected_rows(), dirty.len());
                assert!(Arc::ptr_eq(&initial[0], &after[0]));
                let full = Document::markdown(&text, || false);
                for (n, projection) in after.iter().enumerate() {
                    assert_eq!(
                        **projection,
                        full.line(&text, n, Mode::Reading, None, 0),
                        "{middle} row {n}"
                    );
                }
            }
        }
    }

    #[test]
    fn old_epochs_ime_and_slot_collisions_cannot_validate_unrelated_content() {
        let mut view = Viewport::default();
        let c = &mut view.cache;
        let old = (1, 3, Mode::Live);
        c.epoch = Some(old);
        c.projections.push(Some(Projected {
            line: PROJECTION_SLOTS,
            line_start: 400,
            col: 0,
            active: None,
            content: Arc::default(),
            bytes: 512,
        }));
        c.projected_bytes = 512;
        view.accept_local_parse(3, 3, 0..256);
        view.accept_local_parse(2, 2, 0..256);
        view.cache.preedit_start = Some(0);
        view.accept_local_parse(2, 3, 0..256);
        assert_eq!(view.cache.epoch, Some(old));
        view.cache.preedit_start = None;
        view.accept_local_parse(2, 3, 0..1);
        assert_eq!(view.cache.projected_bytes, 512);
        view.accept_local_parse(2, 4, 1..usize::MAX);
        assert_eq!(view.cache.projected_bytes, 0);
    }
}
