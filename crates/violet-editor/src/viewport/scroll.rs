//! Thumb geometry is shared by painting, track clicks and dragging.
use super::*;
use violet_document::LINE_WINDOW_CHARS;
mod code;
pub(super) use code::Blocks;

// The track uses character coordinates, but drawing and clicks use shaped pixels.
// Keep some text on both sides of the anchor to reuse layouts while scrolling.
pub(super) struct LineWindow {
    base: usize,
    len: usize,
    unit: f64,
}

impl LineWindow {
    pub(super) fn new(text: &Rope, line: &Range<usize>, size: f32) -> Self {
        let base = text.byte_to_char(line.start);
        Self {
            base,
            len: text.byte_to_char(line.end) - base,
            unit: f64::from(size) * 0.6,
        }
    }

    pub(super) fn start(&self, text: &Rope, x: f64, follow: Option<usize>) -> usize {
        let target = follow.map_or_else(
            || (x / self.unit) as usize,
            |b| text.byte_to_char(b) - self.base,
        );
        let step = LINE_WINDOW_CHARS / 4;
        (target / step * step)
            .saturating_sub(step)
            .min(self.len.saturating_sub(LINE_WINDOW_CHARS))
    }

    fn offset(&self, text: &Rope, row: &Visible, x: f64, edge: f32) -> f32 {
        let index = (x / self.unit).min(self.len as f64);
        let col = index as usize;
        let at = |col| f32::from(row.position(text.char_to_byte(self.base + col)).x);
        let start = at(col);
        let advance = at((col + 1).min(self.len)) - start;
        // At 50% the middle character sits at screen center; at 100% the
        // last glyph meets the right edge, independent of tabs and font fallback.
        start + advance * index.fract() as f32 - edge * (index / self.len as f64) as f32
    }
}

#[derive(Clone, Copy)]
pub struct ScrollDrag {
    horizontal: bool,
    grab: f32,
    block: Option<usize>,
}

struct Bar {
    horizontal: bool,
    start: f32,
    thumb: f32,
    travel: f32,
    limit: f64,
}

impl Bar {
    fn new(horizontal: bool, track: f32, limit: f64, offset: f64) -> Option<Self> {
        if limit <= 0. || track < 16. {
            return None;
        }
        let thumb =
            (track * track / (track + limit as f32)).clamp(24f32.min(track * 0.5), track - 1.);
        let travel = track - thumb;
        let start = (offset / limit).clamp(0., 1.) as f32 * travel;
        Some(Self {
            horizontal,
            start,
            thumb,
            travel,
            limit,
        })
    }

    fn grab(&self, at: f32) -> ScrollDrag {
        let grab = if (self.start..=self.start + self.thumb).contains(&at) {
            at - self.start
        } else {
            self.thumb * 0.5
        };
        ScrollDrag {
            horizontal: self.horizontal,
            grab,
            block: None,
        }
    }

    fn offset(&self, at: f32, grab: f32) -> f64 {
        f64::from(((at - grab) / self.travel).clamp(0., 1.)) * self.limit
    }
}

struct Pan<'a> {
    window: Option<&'a LineWindow>,
    edge: f32,
    overflow: f32,
    limit: f64,
}
impl<'a> Pan<'a> {
    fn new(row: &Visible, width: f32, window: Option<&'a LineWindow>) -> Self {
        let end = f32::from(row.layout.width());
        let edge = width - 6.;
        let overflow = if end > width { end - edge } else { 0. };
        let limit = window.map_or(f64::from(overflow), |line| line.len as f64 * line.unit);
        Self {
            window,
            edge,
            overflow,
            limit,
        }
    }

    fn place(&self, text: &Rope, row: &Visible, position: &mut f64, follow: Option<usize>) -> f32 {
        let Self {
            edge,
            overflow,
            window,
            ..
        } = *self;
        let offset = |x: f64| {
            window
                .map_or(x as f32, |line| line.offset(text, row, x, edge))
                .clamp(0., overflow)
        };
        let mut dx = offset(*position);
        if let Some(cursor) = follow {
            let x = f32::from(row.position(cursor).x);
            if x < dx || x > dx + edge {
                let goal = if x < dx { x - 16. } else { x - edge + 16. }.clamp(0., overflow);
                *position = if let Some(line) = window {
                    let ratio = (text.byte_to_char(cursor) - line.base) as f32 / line.len as f32;
                    let at = row.hit(pt(goal + edge * ratio, 0.));
                    (text.byte_to_char(at) - line.base) as f64 * line.unit
                } else {
                    f64::from(goal)
                };
                dx = offset(*position);
                if let Some(line) = window
                    && (x < dx || x > dx + edge)
                {
                    *position = (text.byte_to_char(cursor) - line.base) as f64 * line.unit;
                    dx = offset(*position);
                }
            }
        }
        dx
    }
}

impl Viewport {
    pub fn toggle_wrap(&mut self) {
        self.wrap = !self.wrap;
        self.offset = 0.;
        self.x = 0.;
        self.heights = Heights::default();
        self.follow = self.caret.is_some_and(|c| self.bounds.contains(&c.origin));
    }
    pub fn jump(&mut self, line: usize) {
        self.top = line.saturating_sub(3);
        self.offset = 0.;
        self.x = 0.;
        self.follow = true;
        self.folded.retain(|a, b| !(line > *a && line <= *b));
    }

    pub(super) fn horizontal_offset(
        &mut self,
        text: &Rope,
        row: &Visible,
        width: f32,
        window: Option<LineWindow>,
        follow: Option<usize>,
    ) -> f32 {
        let pan = Pan::new(row, width, window.as_ref());
        self.max_x = self.max_x.max(pan.limit);
        pan.place(text, row, &mut self.x, follow)
    }

    fn vertical_track(&self) -> f32 {
        f32::from(self.bounds.size.height) - if self.max_x > 0. { 12. } else { 0. }
    }

    fn vertical_limit(&self) -> f32 {
        (self.top_padding + self.heights.y(self.heights.count) + 10. - self.vertical_track())
            .max(0.)
    }

    fn scroll_y(&self) -> f32 {
        self.heights.y(self.top) + self.offset + if self.top == 0 { 0. } else { self.top_padding }
    }

    fn set_y(&mut self, y: f32) {
        let body_y = y - self.top_padding;
        self.top = self.heights.row(body_y);
        self.offset = if self.top == 0 {
            y
        } else {
            body_y - self.heights.y(self.top)
        };
    }

    pub(super) fn clamp_scroll(&mut self, w: &mut Window) {
        self.x = self.x.min(self.max_x);
        if self.offset > 0. && self.top == 0 && self.offset > self.vertical_limit() {
            self.offset = self.vertical_limit();
            w.request_animation_frame();
        }
    }

    pub fn at_vertical_edge(&self, down: bool) -> bool {
        if down {
            self.scroll_y() + 1. >= self.vertical_limit()
        } else {
            self.scroll_y() <= 1.
        }
    }

    pub fn scroll(&mut self, delta: Point<Pixels>) {
        self.follow = false;
        if delta.x != px(0.) {
            self.x = (self.x - f64::from(f32::from(delta.x))).clamp(0., self.max_x);
        }
        if delta.y != px(0.) {
            let y = self.scroll_y() - f32::from(delta.y);
            self.set_y(y.clamp(0., self.vertical_limit()));
        }
    }

    pub fn scroll_at(&mut self, position: Point<Pixels>, mut delta: Point<Pixels>) {
        if delta.x != px(0.) && self.blocks.wheel(position, delta.x) {
            delta.x = px(0.);
        }
        self.scroll(delta);
    }

    fn bar(&self, horizontal: bool) -> Option<Bar> {
        let width = f32::from(self.bounds.size.width);
        if horizontal {
            Bar::new(true, width - 12., self.max_x, self.x)
        } else {
            Bar::new(
                false,
                self.vertical_track(),
                self.vertical_limit().into(),
                self.scroll_y().into(),
            )
        }
    }

    pub fn press_scrollbar(&mut self, pos: Point<Pixels>) -> Option<ScrollDrag> {
        if let Some(drag) = self.blocks.press(pos) {
            self.follow = false;
            return Some(drag);
        }
        let p = pos - self.bounds.origin;
        let (bar, at) = if pos.y >= self.bounds.bottom() - px(12.) && self.max_x > 0. {
            (self.bar(true)?, f32::from(p.x))
        } else if pos.x >= self.bounds.right() - px(10.) {
            (self.bar(false)?, f32::from(p.y))
        } else {
            return None;
        };
        let drag = bar.grab(at);
        if !(bar.start..=bar.start + bar.thumb).contains(&at) {
            self.drag_scrollbar(drag, pos);
        }
        Some(drag)
    }

    pub fn drag_scrollbar(&mut self, drag: ScrollDrag, pos: Point<Pixels>) {
        if let Some(block) = drag.block {
            self.follow = false;
            self.blocks.drag(block, drag.grab, pos);
            return;
        }
        let Some(bar) = self.bar(drag.horizontal) else {
            return;
        };
        self.follow = false;
        let p = pos - self.bounds.origin;
        if drag.horizontal {
            self.x = bar.offset(p.x.into(), drag.grab);
        } else {
            self.set_y(bar.offset(p.y.into(), drag.grab) as f32);
        }
    }

    pub(super) fn paint_scrollbars(&self, theme: Theme, w: &mut Window) {
        let color = rgba(if theme.dark { 0xdedcd170 } else { 0x1f1e1d66 });
        if let Some(bar) = self.bar(true) {
            let x = f32::from(self.bounds.left());
            let y = f32::from(self.bounds.bottom()) - 12.;
            w.paint_quad(fill(
                rect(x, y, bar.travel + bar.thumb, 12.),
                rgb(theme.paper),
            ));
            w.paint_quad(fill(
                rect(x, y + 5., bar.travel + bar.thumb, 2.),
                rgb(theme.line),
            ));
            w.paint_quad(
                fill(rect(x + bar.start, y + 3., bar.thumb, 6.), color).corner_radii(px(3.)),
            );
        }
        if let Some(bar) = self.bar(false) {
            let x = f32::from(self.bounds.right()) - 7.;
            let y = f32::from(self.bounds.top()) + bar.start;
            w.paint_quad(fill(rect(x, y, 5., bar.thumb), color).corner_radii(px(2.5)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_tracks_wrapped_height_and_grab_point() {
        let mut view = Viewport {
            bounds: rect(60., 80., 800., 600.),
            top_padding: 10.,
            ..Viewport::default()
        };
        view.heights.reset(1, 20., 800);
        assert!(view.bar(false).is_none() && view.bar(true).is_none());
        view.heights.put(0, 2400.);
        view.set_y(900.);
        let bar = view.bar(false).unwrap();
        let at = pt(856., 80. + bar.start + 7.);
        let drag = view.press_scrollbar(at).unwrap();
        assert_eq!(view.offset, 900.);
        view.drag_scrollbar(drag, at);
        assert!((view.offset - 900.).abs() < 0.001);
        view.drag_scrollbar(drag, pt(856., 680.));
        assert_eq!(view.offset, 1820.);
        view.drag_scrollbar(drag, pt(856., 80.));
        assert_eq!(view.offset, 0.);
        view.heights.reset(60, 20., 800);
        view.scroll(pt(0., -28.));
        assert_eq!((view.top, view.offset), (0, 28.));
        view.scroll(pt(0., -4.));
        assert_eq!((view.top, view.offset), (1, 2.));
    }

    #[test]
    fn window_reuses_nearby_columns_and_reaches_unicode_tail() {
        let t = Rope::from_str(&format!("head\n{}END\r\n", "甲乙\t0".repeat(5000)));
        let range = line_range(&t, 1);
        let line = LineWindow::new(&t, &range, 16.);
        let col = line.start(&t, 55000., None);
        assert_eq!(line.start(&t, 55028., None), col);
        let tail = line.start(&t, 0., Some(range.end));
        let doc = Document::default();
        let p = doc.project(&t, 1, Mode::Source, None, tail, &Default::default());
        assert_eq!(p.end, range.end);
        assert_eq!(p.source(p.text.len()), range.end);
        assert!(p.text.ends_with("END"));
        assert_eq!(t.byte_slice(p.start..p.end).len_chars(), LINE_WINDOW_CHARS);
    }
}
