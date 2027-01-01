//! Column measurements are shared by all visible rows of a table in this pane.
use super::*;
use icu_segmenter::LineSegmenter;
use std::sync::{Arc, Weak};
use violet_document::{Alignment, Table};

const GRID_LIMIT: usize = 12;

#[derive(Clone, Copy)]
pub(super) struct CellBox {
    pub left: Pixels,
    pub align: TextAlign,
    pub first: usize,
    pub last: usize,
}

pub(super) struct Grid {
    table: Arc<Table>,
    samples: Vec<(usize, Arc<Projection>)>,
    width: f32,
    font: f32,
    padding: f32,
    edges: Vec<f32>,
    waiting_at: Option<u64>,
    version: u64,
    metrics: Vec<[f32; 3]>,
    stable: bool,
}

/// An identity-only handle. A tab revisit can reuse widths without holding
/// a table, its sample strings, relative URLs or any original byte offsets.
pub(super) struct Widths {
    owner: Weak<Table>,
    version: u64,
    width: f32,
    font: f32,
    padding: f32,
    edges: Vec<f32>,
}

impl Widths {
    fn fits(&self, table: &Arc<Table>, version: u64, width: f32, font: f32) -> bool {
        self.owner.as_ptr() == Arc::as_ptr(table)
            && self.version == version
            && self.width == width
            && self.font == font
    }
    fn restore(self, table: Arc<Table>) -> Grid {
        Grid {
            table,
            version: self.version,
            width: self.width,
            font: self.font,
            padding: self.padding,
            edges: self.edges,
            samples: Vec::new(),
            waiting_at: None,
            metrics: Vec::new(),
            stable: true,
        }
    }
}

// Match GPUI's line-break opportunities without reshaping individual words.
fn widest_segment(text: &str, line: &gpui::LineLayout) -> f32 {
    let segmenter = LineSegmenter::new_for_non_complex_scripts(Default::default());
    let mut breaks = segmenter.segment_str(text).peekable();
    let mut start = px(0.);
    let mut widest = px(0.);
    for glyph in line.runs.iter().flat_map(|run| &run.glyphs) {
        while breaks.next_if(|&i| i < glyph.index).is_some() {}
        if breaks.next_if_eq(&glyph.index).is_some() {
            widest = widest.max(glyph.position.x - start);
            start = glyph.position.x;
        }
    }
    widest.max(line.width - start).into()
}

impl TextStyle {
    fn cell(font: f32, available: f32, page: &Page<'_>) -> Self {
        Self {
            size: font,
            height: (font * page.fonts.height.clamp(1.35, 1.55)).round(),
            available,
            mono: false,
            wrap: true,
            cell: true,
        }
    }
}

// Preserve compact labels when possible. Shrink the longest columns first,
// then allow headings to wrap when even the heading widths would overflow.
fn fit(width: f32, minimum: f32, labels: &[f32], preferred: &[f32]) -> Vec<f32> {
    let count = labels.len() as f32;
    let total: f32 = preferred.iter().sum();
    let mut header: f32 = labels.iter().sum();
    // A label that fits its fair share should never wrap to save a few pixels
    // for a much longer paragraph in another column.
    let share = ((width - header) / count).max(0.);
    let floor = |label: f32, natural: f32| {
        if natural <= label + share {
            natural
        } else {
            label
        }
    };
    header = labels
        .iter()
        .zip(preferred)
        .map(|(&h, &w)| floor(h, w))
        .sum();
    let mut x = 0.;
    let mut edges = vec![x];
    for (&label, &natural) in labels.iter().zip(preferred) {
        let label = floor(label, natural);
        let allocation = if width >= total {
            natural + (width - total) * natural / total
        } else if width >= header {
            label + (natural - label) * (width - header) / (total - header)
        } else {
            minimum + (label - minimum) * (width - count * minimum) / (header - count * minimum)
        };
        x += allocation;
        edges.push(x.round());
    }
    *edges.last_mut().unwrap() = width;
    edges
}

impl Grid {
    pub(super) fn current(&self, revision: u64) -> bool {
        self.waiting_at.is_none_or(|v| v == revision)
    }

    fn sample(table: &Arc<Table>, page: &Page<'_>) -> Vec<(usize, Arc<Projection>)> {
        let cols = table.align.len();
        let mut cells = Vec::new();
        // Bound first-paint work independently of the number of rows in the file.
        let samples = (96 / cols).clamp(1, 12);
        for n in table.lines.clone().take(samples) {
            if n >= page.text.len_lines() {
                break;
            }
            let row = page
                .doc
                .project(page.text, n, Mode::Reading, None, 0, page.pending);
            if !row
                .row
                .table
                .as_ref()
                .is_some_and(|t| t.lines == table.lines)
            {
                continue;
            }
            cells.extend(row.cells.into_iter().take(96 - cells.len()));
            if cells.len() == 96 {
                break;
            }
        }
        cells
    }

    fn measure(
        table: Arc<Table>,
        prior: Option<&Self>,
        mut samples: Vec<(usize, Arc<Projection>)>,
        width: f32,
        font: f32,
        page: &Page<'_>,
        cache: &MediaCache,
        w: &Window,
    ) -> Self {
        let cols = table.align.len();
        let minimum = (font * 2.1).ceil();
        let mut labels = vec![minimum; cols];
        let mut preferred = labels.clone();
        let mut segments = labels.clone();
        let mut changed = vec![true; cols];
        if let Some(old) = prior.filter(|g| {
            g.waiting_at.is_none() && !g.samples.is_empty() && g.samples.len() == samples.len()
        }) {
            changed.fill(false);
            for ((a, x), (b, y)) in old.samples.iter().zip(&samples) {
                if a != b || !x.same_runs(y) || x.objects().ne(y.objects()) {
                    changed[*a] = true;
                    changed[*b] = true;
                }
            }
            for (i, [label, prefer, segment]) in old.metrics.iter().copied().enumerate() {
                if !changed[i] {
                    labels[i] = label;
                    preferred[i] = prefer;
                    segments[i] = segment;
                }
            }
        }
        let mut waiting = false;
        let style = TextStyle::cell(font, font * 54., page);
        let mut objects = [false, true].map(|header| objects::Objects::new(page, style, header, w));
        for &(col, ref cell) in &samples {
            if !changed[col] || cell.text.is_empty() {
                continue;
            }
            let length = if cell.text.len() > 384 {
                font * 54.
            } else if cell.objects().len() != 0
                || cell.parts.iter().any(|part| part.ink == Ink::Code)
            {
                // Measure the same fixed advances and code padding as the row.
                // Sampling must neither load files nor render TeX on the UI thread.
                let mut p = cell.clone();
                let (images, _) = objects[usize::from(p.row.header)]
                    .resolve(&mut p, |key| cache.measure(key, &mut waiting));
                if p.text.len() > 384 {
                    font * 54.
                } else if let Some(layout) = style.layout(page, &p, &images, false, None, w) {
                    let line = &layout.unwrapped_layout;
                    let object = images
                        .iter()
                        .map(|i| f32::from(i.layout.advance))
                        .fold(0., f32::max);
                    let need = widest_segment(&p.text, line).min(font * 10.).max(object);
                    segments[col] = segments[col].max((need.ceil() + 3.).min(font * 54.));
                    f32::from(line.width)
                } else {
                    font * 3.
                }
            } else {
                let runs: Vec<_> = cell
                    .parts
                    .iter()
                    .map(|part| {
                        page.fonts.table_run(
                            part.visible.len(),
                            part.ink,
                            cell.row.header,
                            page.theme,
                        )
                    })
                    .collect();
                let line =
                    w.text_system()
                        .shape_line(cell.text.clone().into(), px(font), &runs, None);
                let length = f32::from(line.width());
                if length + 3. > labels[col] && segments[col] < font * 10. {
                    let need = widest_segment(&line.text, &line).ceil() + 3.;
                    segments[col] = segments[col].max(need.min(font * 10.));
                }
                length
            };
            let natural = length.ceil() + 3.;
            preferred[col] = preferred[col].max(natural.min(font * 54.));
            if cell.row.header || length <= 3. * font {
                labels[col] = labels[col].max(natural.min(font * 12.));
            }
        }
        // A change to an external image may change a column width without
        // editing the table. Do not carry that measurement across tabs.
        let stable = !waiting
            && page.marked.is_none()
            && page.pending.is_empty()
            && samples.iter().all(|(_, p)| {
                p.objects()
                    .all(|(_, media)| matches!(media, Media::Formula(..)))
            });
        if samples
            .iter()
            .map(|(_, c)| c.estimated_bytes())
            .sum::<usize>()
            > 128 << 10
        {
            samples.clear();
        }
        let metrics = (0..cols)
            .map(|i| [labels[i], preferred[i], segments[i]])
            .collect();
        // Spend spare space on padding only after keeping words and headers intact.
        let needed: f32 = labels.iter().zip(&segments).map(|(&a, &b)| a.max(b)).sum();
        let padding = (width / cols as f32 * 0.071)
            .round()
            .min(((width - needed) / (2. * cols as f32)).floor())
            .clamp(5., 14.);
        for value in labels.iter_mut().chain(&mut preferred).chain(&mut segments) {
            *value += 2. * padding;
        }
        let minimum = minimum + 2. * padding;
        let full = width.max(minimum * cols as f32);
        let mut edges = fit(full, minimum, &labels, &preferred);
        if edges
            .windows(2)
            .zip(&segments)
            .any(|(x, &need)| x[1] - x[0] < need)
        {
            for (label, need) in labels.iter_mut().zip(segments) {
                *label = label.max(need);
            }
            edges = fit(full, minimum, &labels, &preferred);
        }
        Self {
            stable,
            waiting_at: waiting.then_some(cache.revision()),
            version: page.doc.table_sample_version(),
            metrics,
            table,
            samples,
            width,
            font,
            padding,
            edges,
        }
    }
}

impl Viewport {
    pub(super) fn grid_bytes(&self) -> usize {
        self.previous_widths.capacity() * size_of::<Widths>()
            + self
                .previous_widths
                .iter()
                .map(|w| w.edges.capacity() * size_of::<f32>())
                .sum::<usize>()
            + self.grids.capacity() * size_of::<Grid>()
            + self
                .grids
                .iter()
                .map(|g| {
                    g.edges.capacity() * size_of::<f32>()
                        + g.metrics.capacity() * size_of::<[f32; 3]>()
                        + g.samples.capacity() * size_of::<(usize, Arc<Projection>)>()
                        + g.samples
                            .iter()
                            .map(|(_, p)| p.estimated_bytes())
                            .sum::<usize>()
                })
                .sum::<usize>()
    }

    pub(super) fn reuse_widths(&mut self, previous: &mut Self) {
        let mut stash = std::mem::take(&mut previous.previous_widths);
        stash.retain(|w| w.owner.strong_count() != 0);
        for g in previous.grids.drain(..).filter(|g| g.stable) {
            if stash.len() == GRID_LIMIT {
                stash.remove(0);
            }
            stash.push(Widths {
                owner: Arc::downgrade(&g.table),
                width: g.width,
                font: g.font,
                padding: g.padding,
                edges: g.edges,
                version: g.version,
            });
        }
        self.previous_widths = stash;
    }

    fn push_grid(&mut self, grid: Grid) -> usize {
        if self.grids.len() == GRID_LIMIT {
            self.grids.remove(0);
        }
        self.grids.push(grid);
        self.grids.len() - 1
    }

    fn grid_index(
        &mut self,
        table: &Arc<Table>,
        page: &Page<'_>,
        width: f32,
        font: f32,
        cache: &MediaCache,
        w: &Window,
    ) -> usize {
        let version = page.doc.table_sample_version();
        if let Some(i) = self.grids.iter().position(|g| {
            Arc::ptr_eq(&g.table, table)
                && g.width == width
                && g.font == font
                && g.version == version
        }) {
            return i;
        }
        let settled = page.marked.is_none() && page.pending.is_empty();
        if settled
            && let Some(i) = self
                .previous_widths
                .iter()
                .rposition(|w| w.fits(table, version, width, font))
        {
            let widths = self.previous_widths.remove(i);
            return self.push_grid(widths.restore(table.clone()));
        }
        let samples = Grid::sample(table, page);
        if let Some(i) = self.grids.iter().position(|g| {
            g.width == width
                && g.font == font
                && g.table.align == table.align
                && !g.samples.is_empty()
                && g.samples.len() == samples.len()
                && g.samples
                    .iter()
                    .zip(&samples)
                    .all(|((a, x), (b, y))| a == b && x.same_runs(y) && x.objects().eq(y.objects()))
        }) {
            self.grids[i].table = table.clone();
            self.grids[i].version = version;
            self.grids[i].stable &= settled;
            return i;
        }
        self.measured += 1;
        let prior = self
            .grids
            .iter()
            .position(|g| {
                !g.samples.is_empty()
                    && g.width == width
                    && g.font == font
                    && g.table.align == table.align
                    && g.table.lines == table.lines
            })
            .map(|i| self.grids.swap_remove(i));
        self.push_grid(Grid::measure(
            table.clone(),
            prior.as_ref(),
            samples,
            width,
            font,
            page,
            cache,
            w,
        ))
    }

    pub(super) fn paint_table_row(
        &mut self,
        (n, p): (usize, Arc<Projection>),
        space: Bounds<Pixels>,
        page: &Page<'_>,
        cache: &mut MediaCache,
        w: &mut Window,
        cx: &mut App,
    ) -> f32 {
        let table = p.row.table.as_ref().unwrap();
        let width = f32::from(space.size.width);
        let font = (page.fonts.body * 0.85).max(12.).round();
        let index = self.grid_index(table, page, width, font, cache, w);
        let grid = &self.grids[index];
        let full = grid.edges[table.align.len()];
        self.max_x = self.max_x.max(f64::from(full - width));
        let left = f32::from(space.left()) - (self.x as f32).min(full - width);
        let top = f32::from(space.top());
        let padding_y = (font * 0.45).round();
        let mut height = TextStyle::cell(font, width, page).height;
        let first = self.visible.len();
        let mut previous = None;
        let mut offset = 0.;
        let mut source = p.start;
        let mut cells = p.cells.iter().enumerate().peekable();
        while let Some((fragment, &(col, ref content))) = cells.next() {
            if previous != Some(col) {
                offset = 0.;
            }
            previous = Some(col);
            let last = cells
                .peek()
                .map_or(p.end, |(_, (_, c))| c.start.saturating_sub(1));
            let x = left + grid.edges[col];
            let available = grid.edges[col + 1] - grid.edges[col] - grid.padding * 2.;
            let style = TextStyle::cell(font, available, page);
            let Some(mut row) = page.shape(
                (n, fragment),
                content.clone(),
                style,
                &mut self.cache,
                cache,
                w,
            ) else {
                continue;
            };
            let align = match table.align[col] {
                Alignment::Center => TextAlign::Center,
                Alignment::Right => TextAlign::Right,
                _ => TextAlign::Left,
            };
            row.cell = Some(CellBox {
                left: px(x),
                align,
                first: source,
                last,
            });
            source = last + 1;
            row.origin = pt(x + grid.padding, top + padding_y + offset);
            offset += f32::from(row.layout.height());
            height = height.max(offset);
            self.visible.push(row);
        }
        height += padding_y * 2. + 1.;
        let color = rgb(page.theme.line);
        let bounds = Bounds::new(space.origin, size(space.size.width, px(height)));
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            if p.row.header {
                w.paint_quad(
                    fill(bounds, rgb(page.theme.raised)).corner_radii(gpui::Corners {
                        top_left: px(6.),
                        top_right: px(6.),
                        ..Default::default()
                    }),
                );
            }
            for edge in &grid.edges[1..table.align.len()] {
                w.paint_quad(fill(rect(left + edge, top, 1., height), color));
            }
            w.paint_quad(fill(rect(left, top + height - 1., full, 1.), color));
            for row in &mut self.visible[first..] {
                row.bottom = bounds.bottom();
                let x = row.cell.unwrap().left;
                let width = row.layout.wrap_width.unwrap_or_default() + px(grid.padding * 2.);
                let mask = Bounds::new(
                    point(x + px(1.), bounds.top()),
                    size(width - px(1.), px(height - 1.)),
                );
                self.caret = row.paint(page, mask, None, w, cx).or(self.caret);
            }
        });
        height
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels_and_prose_share_a_bounded_width() {
        for width in [180., 240., 615., 1600.] {
            let x = fit(width, 60., &[70., 100., 80.], &[70., 140., 960.]);
            assert_eq!(x[3], width);
            assert!(x.windows(2).all(|w| w[1] - w[0] >= 60.));
            if width == 615. {
                assert_eq!(x[1], 70.);
            }
        }
    }
}

#[test]
fn tab_widths_need_the_same_live_owner_revision_and_geometry() {
    let mut page = Viewport::default();
    let owner = Arc::new(Table {
        align: vec![Alignment::None],
        lines: 0..5,
    });
    let other = Arc::new((*owner).clone());
    let sample = Arc::new(Projection::default());
    let grid = |version, stable| Grid {
        table: owner.clone(),
        samples: vec![(0, sample.clone())],
        width: 600.,
        font: 16.,
        padding: 12.,
        edges: vec![0., 600.],
        waiting_at: None,
        version,
        metrics: vec![[1., 2., 3.]],
        stable,
    };
    page.grids.push(grid(5, true));
    page.grids.push(grid(6, false));
    let mut next = Viewport::default();
    next.reuse_layouts(&mut page);
    assert_eq!(next.previous_widths.len(), 1);
    assert_eq!(Arc::strong_count(&owner), 1);
    assert_eq!(Arc::strong_count(&sample), 1);
    let w = &next.previous_widths[0];
    assert!(w.fits(&owner, 5, 600., 16.));
    assert!(!w.fits(&owner, 6, 600., 16.));
    assert!(!w.fits(&owner, 5, 610., 16.));
    assert!(!w.fits(&owner, 5, 600., 17.));
    assert!(!w.fits(&other, 5, 600., 16.));
    for i in 0..2 * GRID_LIMIT {
        next.push_grid(grid(i as u64, true));
    }
    let mut last = Viewport::default();
    last.reuse_layouts(&mut next);
    assert_eq!(last.previous_widths.len(), GRID_LIMIT);
    drop(owner);
    next.reuse_layouts(&mut last);
    assert!(next.previous_widths.is_empty());
}
