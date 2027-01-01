//! Viewport layout and hit testing use the same shaped rows.
mod cache;
mod data;
mod inline;
mod layout;
mod objects;
mod scroll;
mod table;
mod text;
use super::{Asset, Bitmap, Fonts, MediaCache, Theme};
pub use data::DataView;
use gpui::{
    App, Bounds, ContentMask, Pixels, Point, TextAlign, Window, WrappedLine, fill, point, px, rgb,
    rgba, size,
};
use layout::{ObjectBox, RowLayout};
use objects::PlacedImage;
pub use scroll::ScrollDrag;
use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
    path::Path,
};
use table::{CellBox, Grid};
use text::TextStyle;
use violet_core::{Rope, Selection, boundary, line_range};
use violet_document::{Document, Ink, LONG_LINE_BYTES, Media, Mode, Projection};

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub enum Width {
    #[default]
    Fluid,
    Focus,
    Full,
}
impl Width {
    pub fn next(self) -> Self {
        match self {
            Self::Fluid => Self::Focus,
            Self::Focus => Self::Full,
            Self::Full => Self::Fluid,
        }
    }
}

// Sparse Fenwick tree stores only corrections to estimated line heights.
#[derive(Default)]
struct Heights {
    count: usize,
    base: f32,
    width: i32,
    delta: HashMap<usize, f64>,
    known: HashMap<usize, f32>,
}
impl Heights {
    fn reset(&mut self, count: usize, base: f32, width: i32) {
        if self.count != count || self.base != base || self.width != width {
            *self = Self {
                count,
                base,
                width,
                ..Default::default()
            }
        }
    }
    fn put(&mut self, row: usize, h: f32) {
        if h == self.base && !self.known.contains_key(&row) {
            return;
        }
        let offset = h - self.known.insert(row, h).unwrap_or(self.base);
        if offset.abs() < 0.001 {
            return;
        }
        let mut at = row + 1;
        while at <= self.count {
            *self.delta.entry(at).or_default() += f64::from(offset);
            at += at.isolate_lowest_one();
        }
    }
    fn y(&self, mut row: usize) -> f32 {
        let mut y = row as f64 * f64::from(self.base);
        while row > 0 {
            y += self.delta.get(&row).copied().unwrap_or_default();
            row &= row - 1;
        }
        y as f32
    }
    fn row(&self, y: f32) -> usize {
        // At each descending bit, delta[next] covers exactly row..next.
        let mut row = 0;
        let mut correction = 0.;
        let mut bit = self.count.checked_next_power_of_two().unwrap_or(0);
        while bit > 0 {
            let next = row + bit;
            if next < self.count {
                let sum = correction + self.delta.get(&next).copied().unwrap_or_default();
                if (next as f64 * f64::from(self.base) + sum) as f32 <= y {
                    row = next;
                    correction = sum;
                }
            }
            bit >>= 1;
        }
        row
    }
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(x), px(y)), size(px(w.max(0.)), px(h.max(0.))))
}
fn pt(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}
struct Visible {
    n: usize,
    content: std::sync::Arc<Projection>,
    layout: std::rc::Rc<RowLayout>,
    origin: Point<Pixels>,
    bottom: Pixels,
    cell: Option<CellBox>,
    images: Vec<PlacedImage>,
}
impl Visible {
    fn contains(&self, b: usize) -> bool {
        if let Some(cell) = self.cell {
            (cell.first..=cell.last).contains(&b)
        } else {
            (self.content.start..=self.content.end).contains(&b)
        }
    }
    fn align_offset(&self, line: usize) -> Pixels {
        let Some(cell) = self.cell else {
            return self.layout.indent(line);
        };
        let free = self.layout.wrap_width.unwrap_or_default() - self.layout.line_width(line);
        match cell.align {
            TextAlign::Left => px(0.),
            TextAlign::Center => free * 0.5,
            TextAlign::Right => free,
        }
    }
    fn position(&self, b: usize) -> Point<Pixels> {
        self.caret_bounds(b).origin
    }
    fn caret_bounds(&self, b: usize) -> Bounds<Pixels> {
        let (line, x) = self.visual_coords(self.content.visible(b));
        let metrics = self.layout.line(line);
        Bounds::new(
            point(x, self.origin.y + metrics.top),
            size(px(1.5), metrics.height),
        )
    }
    fn visual_coords(&self, index: usize) -> (usize, Pixels) {
        let (line, x) = self.layout.coords(index);
        (line, self.origin.x + (x + self.align_offset(line)))
    }
    fn hit(&self, p: Point<Pixels>) -> usize {
        if self.content.text.is_empty() && !self.images.is_empty() {
            return self.content.start;
        }
        let pos = p - self.origin;
        let line = self.layout.line_at(pos.y);
        let i = self.layout.hit(line, pos.x - self.align_offset(line));
        self.content.source(i)
    }
}
#[derive(Default)]
pub struct Viewport {
    pub diff: Option<std::sync::Arc<[u8]>>,
    cache: cache::LayoutCache,
    data: Option<Box<data::Layout>>,
    revealed: Option<usize>,
    pub shaped: usize,
    pub measured: usize,
    heights: Heights,
    visible: Vec<Visible>,
    grids: Vec<Grid>,
    previous_widths: Vec<table::Widths>,
    pub bounds: Bounds<Pixels>,
    pub top: usize,
    pub offset: f32,
    top_padding: f32,
    pub x: f64,
    max_x: f64,
    blocks: scroll::Blocks,
    pub wrap: bool,
    pub follow: bool,
    pub folded: BTreeMap<usize, usize>,
    pub width: Width,
    pub caret: Option<Bounds<Pixels>>,
    pub anchor: usize,
}
impl Viewport {
    pub fn invalidate(&mut self) {
        self.max_x = 0.;
        self.blocks = Default::default();
        self.revealed = None;
        self.data = None;
        self.cache = Default::default();
        self.heights = Default::default();
        self.visible.clear();
        self.grids.clear();
        self.previous_widths.clear();
        self.folded.clear();
    }
    fn at(&self, p: Point<Pixels>) -> Option<&Visible> {
        let mut rows = self.visible.iter().skip_while(|r| r.bottom <= p.y);
        let mut row = rows.next()?;
        if row.cell.is_some() {
            let n = row.n;
            for next in rows.take_while(|next| next.n == n) {
                if next.cell.is_some_and(|cell| {
                    cell.left <= p.x && (cell.left > row.cell.unwrap().left || next.origin.y <= p.y)
                }) {
                    row = next;
                }
            }
        }
        Some(row)
    }
    pub fn hit(&self, p: Point<Pixels>) -> Option<usize> {
        let row = self.at(p).or_else(|| self.visible.last())?;
        Some(row.hit(p))
    }
    pub fn vertical(&self, b: usize, down: bool, page: bool) -> Option<usize> {
        let index = self.visible.iter().position(|r| r.contains(b))?;
        let row = &self.visible[index];
        let caret = row.caret_bounds(b);
        if page && row.layout.wrap_boundaries.is_empty() {
            return None;
        }
        // Cross exactly one visual edge. A tall formula must not skip the
        // shorter continuation directly above or below it.
        let mut aim = point(
            caret.left(),
            if down {
                caret.bottom() + px(0.5)
            } else {
                caret.top() - px(0.5)
            },
        );
        if page {
            let step = (self.bounds.size.height - caret.size.height).max(caret.size.height);
            aim.y = caret.center().y + if down { step } else { -step };
        }
        if !row.layout.wrap_boundaries.is_empty() && row.cell.is_none() {
            let last = row.origin.y + row.layout.height();
            if aim.y >= row.origin.y && aim.y < last {
                return Some(row.hit(aim));
            }
            if page
                && (if down {
                    caret.bottom() < last
                } else {
                    caret.top() > row.origin.y
                })
            {
                aim.y = aim.y.clamp(row.origin.y, last - px(0.5));
                return Some(row.hit(aim));
            }
        }
        if row.cell.is_none() {
            if down && aim.y >= row.origin.y + row.layout.height() {
                aim.y = aim.y.max(row.bottom + px(0.5));
            } else if !down && aim.y < row.origin.y {
                aim.y = aim
                    .y
                    .min(self.visible.get(index.checked_sub(1)?)?.bottom - px(0.5));
            }
        } else if let Some(cell) = row.cell {
            // Move past the padding and unused space beneath a short cell.
            if down && aim.y >= row.origin.y + row.layout.height() {
                let next = self.visible.get(index + 1);
                aim.y = next
                    .filter(|other| {
                        other.n == row.n && other.cell.is_some_and(|c| c.left == cell.left)
                    })
                    .map_or(row.bottom, |other| other.origin.y)
                    + px(1.);
            } else if !down && aim.y < row.origin.y {
                let first = self.visible[..=index].partition_point(|other| other.n < row.n);
                if index == first
                    || self.visible[index - 1]
                        .cell
                        .is_none_or(|c| c.left != cell.left)
                {
                    aim.y = self.visible.get(first.checked_sub(1)?)?.bottom - px(1.);
                }
            }
        }
        if aim.y < self.bounds.top() || aim.y > self.bounds.bottom() {
            return None;
        }
        self.at(aim).map(|target| target.hit(aim))
    }
    /// Explicit document links only. A book can never turn plain words into
    /// filesystem or OS targets, even when Ctrl is held.
    pub fn link_at(&self, p: Point<Pixels>) -> Option<&str> {
        let row = self.at(p)?;
        let b = row.hit(p);
        for m in &row.content.row.marks {
            if m.outer.start <= b
                && b <= m.outer.end
                && let Some(link) = &m.link
            {
                return Some(link.as_ref());
            }
        }
        None
    }
    pub fn click_target(&self, p: Point<Pixels>) -> Option<String> {
        if let Some(link) = self.link_at(p) {
            return Some(link.to_owned());
        }
        let row = self.at(p)?;
        let b = row.hit(p);
        let index = row.content.visible(b);
        let s = &row.content.text;
        let i = s.floor_char_boundary(index.min(s.len()));
        let sep = |c: char| c.is_whitespace() || "`'\"()<>[]{}，。；、,".contains(c);
        let a = s[..i]
            .rfind(sep)
            .map_or(0, |j| j + s[j..].chars().next().unwrap().len_utf8());
        let z = s[i..].find(sep).map_or(s.len(), |j| i + j);
        let path = s[a..z].trim_end_matches('.');
        (!path.is_empty()).then(|| path.into())
    }
    pub fn toggle_fold(&mut self, doc: &Document, line: usize) {
        let Some((&start, &end)) = doc.folds.range(..=line).rev().find(|(_, e)| **e >= line) else {
            return;
        };
        if self.folded.remove(&start).is_none() {
            self.folded.insert(start, end);
            if self.top > start && self.top <= end {
                self.top = start;
                self.offset = 0.;
            }
        }
        self.heights = Default::default();
    }
}
/// Sorted by start byte. `through` is the prefix maximum end, so a long
/// annotation can overlap shorter marks without a full scan on every row.
pub struct Highlight {
    pub range: Range<usize>,
    pub through: usize,
    pub color: u32,
    pub underline: bool,
}
pub struct Page<'a> {
    pub annotations: &'a [Highlight],
    pub first_line: usize,
    pub revision: u64,
    pub parsed: u64,
    pub text: &'a Rope,
    pub doc: &'a Document,
    pub pending: &'a violet_document::Pending,
    pub mode: Mode,
    pub path: &'a Path,
    pub selections: &'a [Selection],
    pub selecting: bool,
    pub focus: bool,
    pub theme: Theme,
    pub fonts: &'a Fonts,
    pub marked: Option<Range<usize>>,
    pub highlight: Option<Range<usize>>,
}
impl Viewport {
    // hygiene: allow-long(reason="A single ordered viewport pass computes clipping, visible rows, cursor and hit targets.")
    pub fn paint(
        &mut self,
        bounds: Bounds<Pixels>,
        page: Page<'_>,
        cache: &mut MediaCache,
        w: &mut Window,
        cx: &mut App,
    ) {
        self.shaped = 0;
        self.measured = 0;
        let metrics_changed = self.cache.begin(&page, w.scale_factor());
        if metrics_changed {
            self.grids.clear();
            self.previous_widths.clear();
        } else {
            // Only provisional column widths depend on pending media.
            self.grids.retain(|grid| grid.current(cache.revision()));
        }
        let t = page.text;
        let theme = page.theme;
        let fonts = page.fonts;
        let src = page.mode == Mode::Source;
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        self.blocks.begin(&page, width, metrics_changed);
        if width < 30. || height < 4. {
            return;
        }
        let left = f32::from(bounds.left());
        let top = f32::from(bounds.top());
        let pad = if src {
            64.
        } else {
            match self.width {
                Width::Fluid => (width * 0.06).max(14.),
                Width::Focus => ((width - 860.) * 0.5).max(18.),
                Width::Full => 16.,
            }
        };
        let available = (width - pad - if src { 12. } else { pad }).max(24.);
        let base = if src {
            fonts.code * 1.55
        } else {
            fonts.body * fonts.height
        };
        let cursor = boundary(t, page.selections.last().map_or(0, |s| s.head));
        let cur = t.byte_to_line(cursor);
        self.heights.reset(t.len_lines(), base, available as i32);
        self.top = self.top.min(t.len_lines() - 1);
        if self.follow {
            self.folded.retain(|a, b| !(cur > *a && cur <= *b));
            let y = self.heights.y(cur) - self.heights.y(self.top) - self.offset;
            if (y < 0. && self.top != cur) || y + base > height - 10. {
                self.top = self
                    .heights
                    .row((self.heights.y(cur) - height * 0.38).max(0.));
                self.offset = 0.;
            }
        }
        self.bounds = bounds;
        self.max_x = 0.;
        self.visible.clear();
        self.caret = None;
        // Hit-test the same projection from mouse-down through mouse-up. Only
        // a caret or IME composition, not a range endpoint, reveals markup.
        let active = if !page.focus || page.mode != Mode::Live {
            None
        } else if page.selecting && page.marked.is_none() {
            self.revealed.filter(|&b| b <= t.len_bytes())
        } else {
            (page.marked.is_some() || page.selections.last().is_some_and(|s| s.anchor == s.head))
                .then_some(cursor)
        };
        self.revealed = active;
        let active_line = active
            .filter(|&b| b != cursor)
            .map_or(cur, |b| t.byte_to_line(b));
        if !src
            && let Some((lines, media)) = page.doc.diagram(self.top, page.pending)
            && self.top != lines.start
            && (active.is_none() || !lines.contains(&active_line))
            && cache.diagram(media, theme.dark).is_some()
        {
            self.top = lines.start;
            self.offset = 0.;
        }
        self.anchor = t.line_to_byte(self.top);
        let mut n = self.top;
        self.top_padding = if src { 10. } else { 25. };
        let mut y = top - self.offset + if self.top == 0 { self.top_padding } else { 0. };
        let pair = if src && page.focus {
            violet_core::bracket_pair(t, cursor)
        } else {
            None
        };
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            while n < t.len_lines() && y < top + height + base {
                let lr = line_range(t, n);
                let long = lr.len() > LONG_LINE_BYTES;
                let follow = (n == cur && self.follow).then_some(cursor);
                let window = long.then(|| scroll::LineWindow::new(t, &lr, fonts.code));
                let col = window.as_ref().map_or(0, |line| {
                    line.start(t, self.blocks.offset(n).unwrap_or(self.x), follow)
                });
                let next = self.folded.get(&n).map_or(n + 1, |end| end + 1);
                if !src
                    && !long
                    && let Some((lines, media)) = page.doc.diagram_start(n, page.pending)
                    && (active.is_none() || !lines.contains(&active_line))
                    && !self.folded.contains_key(&lines.start)
                    && let Some(bitmap) = cache.diagram(media, theme.dark)
                {
                    for line in n + 1..lines.end {
                        self.heights.put(line, 0.);
                    }
                    let end = line_range(t, lines.end - 1).end;
                    let scale = (available / bitmap.w)
                        .min(fonts.body / 19.)
                        .min(900. / bitmap.h);
                    let (iw, ih) = (bitmap.w * scale, bitmap.h * scale);
                    let lh = ih + 12.;
                    let p = std::sync::Arc::new(Projection::empty(lr.start..end));
                    let style = TextStyle {
                        size: fonts.body,
                        height: lh,
                        available,
                        mono: false,
                        wrap: true,
                        cell: false,
                    };
                    if let Some(mut row) = page.shape((n, 0), p, style, &mut self.cache, cache, w) {
                        row.origin = pt(left + pad + (available - iw) * 0.5, y);
                        row.bottom = px(y + lh);
                        row.images.push(PlacedImage::centered(0, bitmap, scale));
                        row.paint(&page, bounds, None, w, cx);
                        self.visible.push(row);
                        self.heights.put(n, lh);
                        y += lh;
                        n = lines.end;
                        continue;
                    }
                }
                let p = self
                    .cache
                    .project(&page, n, lr.start, active, active_line, col);
                if p.hidden {
                    self.heights.put(n, 0.);
                    n = next;
                    continue;
                }
                if p.row.table.is_some() {
                    let space = rect(left + pad, y, available, height);
                    let row_h = self.paint_table_row((n, p), space, &page, cache, w, cx);
                    self.heights.put(n, row_h);
                    y += row_h;
                    n = next;
                    continue;
                }
                let heading = p.row.heading;
                let mono = src || p.row.code || long;
                let sz = if src {
                    fonts.code
                } else if mono {
                    fonts.code + 1.
                } else {
                    fonts.body
                        * match heading {
                            0 => 1.,
                            1 => 1.58,
                            2 => 1.29,
                            _ => 1.15,
                        }
                };
                let lh = sz
                    * if mono {
                        1.55
                    } else {
                        match heading {
                            0 => fonts.height,
                            1 => 1.24,
                            2 => 1.30,
                            _ => 1.36,
                        }
                    };
                let margin = if heading > 0 && n > 0 { 12. } else { 0. };
                let inset = if p.row.quote {
                    24.
                } else if p.row.code {
                    12.
                } else {
                    0.
                };
                // The gap owns one compact line box, including selection and caret.
                let compact = !mono && p.text.is_empty();
                let style = TextStyle {
                    size: sz,
                    height: if compact { lh * 0.55 } else { lh },
                    available: (available - 2. * inset).max(20.),
                    mono,
                    wrap: !mono || (src && self.wrap && !long),
                    cell: false,
                };
                let Some(mut row) = page.shape((n, 0), p, style, &mut self.cache, cache, w) else {
                    n = next;
                    continue;
                };
                let lh = f32::from(row.layout.line(0).height);
                let content_h = f32::from(row.layout.height());
                let spacing = if heading > 0 {
                    9.
                } else if !src && row.layout.indent(1) > px(0.) {
                    fonts.body * 0.42
                } else {
                    0.
                };
                let row_h = content_h + margin + spacing;
                if row.content.row.code {
                    row.origin.y = px(y);
                    let track = self.blocks.record(
                        &page,
                        (self.visible.len(), &row),
                        (active, follow),
                        rect(left + pad, y, available, row_h),
                        window,
                    );
                    y += row_h + track;
                    row.bottom = px(y);
                    self.heights.put(n, row_h + track);
                    self.visible.push(row);
                    n = next;
                    continue;
                }
                self.heights.put(n, row_h);
                // The first row also owns the document's initial top padding.
                if n == self.top && y + row_h <= top {
                    let offset = (row_h - height + lh).max(0.);
                    y += self.offset - offset;
                    self.offset = offset;
                }
                let mut dx = inset;
                if !style.wrap {
                    dx -= self.horizontal_offset(t, &row, style.available, window, follow);
                }
                row.origin += pt(left + pad + dx, y + margin);
                row.bottom = px(y + row_h);
                if src && n == cur && page.focus {
                    let active_y = if row.layout.wrap_boundaries.is_empty() {
                        y
                    } else {
                        f32::from(row.position(cursor).y)
                    };
                    w.paint_quad(fill(
                        rect(left, active_y, width, lh),
                        rgba(if theme.dark { 0xffffff08 } else { 0x00000007 }),
                    ));
                }
                if row.content.row.quote {
                    w.paint_quad(fill(rect(left + pad, y, 6., row_h), rgb(theme.line)));
                }
                if row.content.row.rule {
                    w.paint_quad(fill(
                        rect(left + pad, y + row_h * 0.5, available, 1.),
                        rgb(theme.line),
                    ));
                }
                let mask = rect(left + pad - 2., top, available + 4., height);
                self.caret = row.paint(&page, mask, pair, w, cx).or(self.caret);
                if src {
                    if let Some(sign) = self.diff.as_ref().and_then(|lines| lines.get(n))
                        && let Some(color) = match sign {
                            b'+' => Some(theme.literal),
                            b'-' => Some(theme.accent),
                            b'@' => Some(theme.link),
                            _ => None,
                        }
                    {
                        w.paint_quad(fill(rect(left + 2., y, 3., row_h), rgb(color)));
                    }
                    let label = format!("{}", page.first_line + n + 1);
                    let run = fonts.run(
                        label.len(),
                        if n == cur { Ink::Normal } else { Ink::Muted },
                        true,
                        false,
                        theme,
                    );
                    let number = w
                        .text_system()
                        .shape_line(label.into(), px(12.), &[run], None);
                    let _ = number.paint(
                        pt(left + 48. - f32::from(number.width()), y),
                        px(lh),
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
                if next > n + 1 {
                    let hint = format!("  …  {} lines", next - n - 1);
                    let note = w.text_system().shape_line(
                        hint.clone().into(),
                        px(13.),
                        &[fonts.run(hint.len(), Ink::Link, true, false, theme)],
                        None,
                    );
                    let _ = note.paint(
                        row.position(row.content.end),
                        row.caret_bounds(row.content.end).size.height,
                        TextAlign::Left,
                        None,
                        w,
                        cx,
                    );
                }
                self.visible.push(row);
                y += row_h;
                n = next;
            }
            let bottom = bounds.bottom() - px(if self.max_x > 0. { 12. } else { 0. });
            self.caret = self
                .blocks
                .paint(&mut self.visible, &page, bottom, w, cx)
                .or(self.caret);
            self.clamp_scroll(w);
            self.paint_scrollbars(theme, w);
        });
        if self.follow && page.focus && page.mode != Mode::Reading {
            if let Some(caret) = self.bounds_at(cursor) {
                let bottom = bounds.bottom() - px(if self.max_x > 0. { 12. } else { 0. });
                let bottom = self.blocks.caret_bottom(cur, bottom);
                let dy = if caret.top() < bounds.top() {
                    caret.top() - bounds.top() - px(4.)
                } else if caret.bottom() > bottom {
                    caret.bottom() - bottom + px(4.)
                } else {
                    px(0.)
                };
                let dx = if !src
                    && self
                        .visible
                        .iter()
                        .any(|row| row.cell.is_some() && row.contains(cursor))
                {
                    let x = f32::from(caret.left()) - left - pad;
                    x - x.clamp(3., available - 3.)
                } else {
                    0.
                };
                if dy != px(0.) || dx != 0. {
                    self.scroll(point(px(-dx), -dy));
                    w.request_animation_frame();
                }
            } else if self.top != cur {
                self.top = cur;
                self.offset = 0.;
                w.request_animation_frame();
            }
        }
        self.shaped = self.cache.shaped;
        self.follow = false;
    }
    /// Wall time spent rebuilding shaped row layouts on cache misses.
    /// Excludes projection, cache hits, table sampling, painting and presentation.
    pub fn layout_time(&self) -> std::time::Duration {
        self.cache.layout_time
    }
    pub fn visible_lines(&self) -> Range<usize> {
        self.top..self.visible.last().map_or(self.top + 1, |row| row.n + 1)
    }
    pub fn row_at(&self, p: Point<Pixels>) -> Option<usize> {
        self.visible
            .iter()
            .find(|row| row.bottom > p.y)
            .map(|r| r.n)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "release benchmark"]
    fn reverse_lookup() {
        let mut h = Heights::default();
        h.reset(1_000_000, 20., 800);
        for i in (0..1_000_000).step_by(101) {
            h.put(i, 31.);
        }
        let start = std::time::Instant::now();
        let total: usize = (0..100_000)
            .map(|i: usize| h.row((i * 7919 % 20_000_000) as f32))
            .sum();
        println!("reverse {:?} checksum {total}", start.elapsed());
        for i in 0..100_000usize {
            let y = (i * 7919 % 20_000_000) as f32;
            let row = h.row(y);
            assert!(h.y(row) <= y && h.y(row + 1) > y);
        }
    }
    #[test]
    fn sparse_positions() {
        let mut h = Heights::default();
        h.reset(1_000_000, 20., 800);
        h.put(1, 40.);
        h.put(3, 0.);
        assert_eq!(h.y(2), 60.);
        assert_eq!(h.row(59.), 1);
        assert_eq!(h.row(80.), 4);
        assert!(h.delta.len() < 50);
        assert_eq!(h.row(2_000_000.), 100_000);
        for n in [1, 7, 32, 123] {
            h.reset(n, 20., 800);
            for i in 0..n {
                h.put(i, ((i * 31) % 5 * 9) as f32);
            }
            let edges: Vec<_> = (0..n).map(|i| h.y(i)).collect();
            for y in 0..n * 30 {
                assert_eq!(
                    h.row(y as f32),
                    edges.partition_point(|x| *x <= y as f32).saturating_sub(1)
                );
            }
        }
    }
    #[test]
    fn themes() {
        assert_eq!(Theme::load(true).paper, 0x262624);
        assert_eq!(Theme::load(false).accent, 0xd97757);
    }
}
