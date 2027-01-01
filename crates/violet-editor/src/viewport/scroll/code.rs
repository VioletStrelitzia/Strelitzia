//! A code block scrolls as one surface. Width comes from shaped, visible rows;
//! no preflight scan or second shaping pass over a large fence.
use super::*;

const TRACK: f32 = 14.;
const REMEMBER: usize = 32;

#[derive(Default)]
pub(in crate::viewport) struct Blocks {
    visible: Vec<Block>,
    recent: Vec<Position>,
    windows: Vec<(usize, LineWindow)>,
    epoch: Option<(u64, u64, i32)>,
}

#[derive(Default)]
struct Position {
    key: usize,
    lines: Range<usize>,
    x: f64,
    limit: f64,
}

struct Block {
    pos: Position,
    rows: Range<usize>,
    area: Bounds<Pixels>,
    track: Option<Bounds<Pixels>>,
    inset: f32,
    first: bool,
    last: bool,
}

impl Block {
    fn content_width(&self) -> f32 {
        (f32::from(self.area.size.width) - self.inset * 2.).max(0.)
    }

    fn place_track(&mut self, bottom: Pixels) -> Pixels {
        let end = self.area.bottom().min(bottom);
        let width = self.content_width();
        self.track = (self.pos.limit > 0. && end - self.area.top() >= px(TRACK) && width >= 16.)
            .then(|| {
                rect(
                    f32::from(self.area.left()) + self.inset,
                    f32::from(end) - TRACK,
                    width,
                    TRACK,
                )
            });
        self.track.map_or(end, |r| r.top())
    }

    fn bar(&self) -> Option<Bar> {
        Bar::new(
            true,
            self.track?.size.width.into(),
            self.pos.limit,
            self.pos.x,
        )
    }
    fn set_x(&mut self, x: f64) {
        self.pos.x = x.clamp(0., self.pos.limit);
    }
}

impl Blocks {
    pub(in crate::viewport) fn begin(&mut self, page: &Page<'_>, width: f32, changed: bool) {
        self.windows.clear();
        let epoch = (page.revision, page.parsed, width as i32);
        let remeasure = self.epoch.replace(epoch) != Some(epoch) || changed;
        if remeasure || page.mode == Mode::Source {
            self.recent.clear();
        }
        if page.mode == Mode::Source {
            self.visible.clear();
            return;
        }
        for mut block in self.visible.drain(..) {
            if block.pos.limit <= 0. {
                continue;
            }
            if remeasure {
                block.pos.limit = 0.;
            }
            if self.recent.len() == REMEMBER {
                self.recent.remove(0);
            }
            self.recent.push(block.pos);
        }
    }

    pub(in crate::viewport) fn offset(&self, n: usize) -> Option<f64> {
        self.visible
            .iter()
            .rev()
            .map(|b| &b.pos)
            .chain(self.recent.iter().rev())
            .find(|p| p.lines.contains(&n))
            .map(|p| p.x)
    }

    fn start(
        &mut self,
        page: &Page<'_>,
        row: &Visible,
        active: Option<usize>,
        index: usize,
        area: Bounds<Pixels>,
    ) {
        let n = row.n;
        let text = page.text;
        let group = row
            .content
            .row
            .group
            .as_ref()
            .expect("code row has a group");
        let key = text.byte_to_line(group.start);
        let last = text.byte_to_line(group.end.saturating_sub(1));
        let hide = !active.is_some_and(|c| group.start <= c && c <= group.end);
        let hidden = |i| usize::from(hide && page.doc.fence_at(i, page.pending));
        let lines = key + hidden(key)..last + 1 - hidden(last);
        let mut pos = self
            .recent
            .iter()
            .position(|p| p.key == key)
            .map(|i| self.recent.remove(i))
            .unwrap_or_default();
        pos.key = key;
        pos.lines = lines;
        self.visible.push(Block {
            first: n == pos.lines.start,
            last: false,
            pos,
            rows: index..index,
            area,
            inset: if row.content.row.quote { 24. } else { 12. },
            track: None,
        });
    }

    /// The caller adds the returned track height to the last visible code line.
    pub(in crate::viewport) fn record(
        &mut self,
        page: &Page<'_>,
        (index, row): (usize, &Visible),
        (active, follow): (Option<usize>, Option<usize>),
        area: Bounds<Pixels>,
        window: Option<LineWindow>,
    ) -> f32 {
        if !self
            .visible
            .last()
            .is_some_and(|b| b.rows.end == index && b.pos.lines.contains(&row.n))
        {
            self.start(page, row, active, index, area);
        }
        let b = self.visible.last_mut().unwrap();
        let width = b.content_width().max(20.);
        let pan = Pan::new(row, width, window.as_ref());
        b.pos.limit = b.pos.limit.max(pan.limit);
        if follow.is_some() {
            b.pos.x = b.pos.x.min(pan.limit);
            pan.place(page.text, row, &mut b.pos.x, follow);
        }
        if let Some(window) = window {
            self.windows.push((index, window));
        }
        b.rows.end = index + 1;
        b.last = row.n + 1 == b.pos.lines.end;
        let extra = if b.last && b.pos.limit > 0. {
            TRACK
        } else {
            0.
        };
        b.area.size.height = area.bottom() - b.area.top() + px(extra);
        extra
    }

    // Assign the same final x to every line, even if the active line came last.
    pub(in crate::viewport) fn paint(
        &mut self,
        rows: &mut [Visible],
        page: &Page<'_>,
        bottom: Pixels,
        w: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let mut caret = None;
        let theme = page.theme;
        let mut windows = self.windows.iter().peekable();
        for b in &mut self.visible {
            b.set_x(b.pos.x);
            let area = b.area;
            let up = if b.first { 6. } else { 0. };
            let down = if b.last { 6. } else { 0. };
            let x = f32::from(area.left());
            let y = f32::from(area.top());
            let width = f32::from(area.size.width);
            let height = f32::from(area.size.height);
            let available = b.content_width();
            w.paint_quad(
                fill(
                    rect(x, y - up, width, height + up + down),
                    rgb(theme.raised),
                )
                .corner_radii(gpui::Corners {
                    top_left: px(up),
                    top_right: px(up),
                    bottom_left: px(down),
                    bottom_right: px(down),
                }),
            );
            if b.inset > 12. {
                w.paint_quad(fill(rect(x, y, 6., height), rgb(theme.line)));
            }
            let stop = b.place_track(bottom);
            let mask = rect(
                x + b.inset - 1.,
                y,
                available + 2.,
                f32::from(stop - area.top()),
            );
            for i in b.rows.clone() {
                let row = &mut rows[i];
                let dx = if let Some((_, line)) = windows.next_if(|(index, _)| *index == i) {
                    let pan = Pan::new(row, available, Some(line));
                    let mut position = b.pos.x;
                    pan.place(page.text, row, &mut position, None)
                } else {
                    b.pos.x as f32
                };
                row.origin.x = px(x + b.inset - dx);
                caret = row.paint(page, mask, None, w, cx).or(caret);
            }
            if let (Some(track), Some(bar)) = (b.track, b.bar()) {
                let x = f32::from(track.left());
                let y = f32::from(track.top());
                let color = rgba(if theme.dark { 0xdedcd18c } else { 0x1f1e1d80 });
                w.paint_quad(fill(rect(x, y + 6., available, 2.), rgb(theme.line)));
                w.paint_quad(
                    fill(rect(x + bar.start, y + 4., bar.thumb, 6.), color).corner_radii(px(3.)),
                );
            }
        }
        caret
    }

    pub(in crate::viewport) fn caret_bottom(&self, line: usize, bottom: Pixels) -> Pixels {
        self.visible
            .iter()
            .find(|b| b.pos.lines.contains(&line))
            .and_then(|b| b.track)
            .map_or(bottom, |track| track.top().min(bottom))
    }

    pub(super) fn wheel(&mut self, at: Point<Pixels>, delta: Pixels) -> bool {
        let Some(b) = self.visible.iter_mut().find(|b| b.area.contains(&at)) else {
            return false;
        };
        b.set_x(b.pos.x - f64::from(f32::from(delta)));
        true
    }

    pub(super) fn press(&mut self, at: Point<Pixels>) -> Option<ScrollDrag> {
        let b = self
            .visible
            .iter_mut()
            .find(|b| b.track.is_some_and(|r| r.contains(&at)))?;
        let x = f32::from(at.x - b.track?.left());
        let bar = b.bar()?;
        let mut drag = bar.grab(x);
        drag.block = Some(b.pos.key);
        if !(bar.start..=bar.start + bar.thumb).contains(&x) {
            b.set_x(bar.offset(x, drag.grab));
        }
        Some(drag)
    }

    pub(super) fn drag(&mut self, key: usize, grab: f32, at: Point<Pixels>) {
        if let Some(b) = self.visible.iter_mut().find(|b| b.pos.key == key)
            && let (Some(track), Some(bar)) = (b.track, b.bar())
        {
            b.set_x(bar.offset((at.x - track.left()).into(), grab));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(key: usize, top: f32, limit: f64) -> Block {
        let mut b = Block {
            pos: Position {
                key,
                lines: key + 1..key + 3,
                x: 0.,
                limit,
            },
            rows: 0..2,
            area: rect(100., top, 224., 80.),
            track: None,
            inset: 12.,
            first: true,
            last: true,
        };
        b.place_track(px(600.));
        b
    }

    #[test]
    fn track_sticks_to_viewport_and_releases_space_when_the_bottom_enters() {
        let mut block = sample(5, 120., 300.);
        block.area.size.height = px(900.);
        assert_eq!(block.place_track(px(600.)), px(586.));
        assert_eq!(block.track.unwrap().right(), px(312.));
        assert_eq!(block.track.unwrap().bottom(), px(600.));
        assert_eq!(block.place_track(px(1100.)), px(1006.));
        block.pos.limit = 0.;
        assert_eq!(block.place_track(px(1100.)), px(1020.));
        assert!(block.track.is_none());
    }

    #[test]
    fn wheel_drag_and_track_click_are_scoped_to_the_pointed_block() {
        let mut v = Viewport {
            bounds: rect(0., 0., 700., 580.),
            max_x: 300.,
            ..Default::default()
        };
        v.blocks.visible.extend([
            sample(1, 10., 200.),
            sample(8, 150., 600.),
            sample(20, 300., 0.),
        ]);
        v.scroll_at(pt(202., 30.), pt(-100., 0.));
        assert_eq!(v.blocks.offset(2), Some(100.));
        assert_eq!(v.blocks.offset(3), Some(100.));
        assert_eq!(v.blocks.visible[1].pos.x, 0.);
        assert_eq!(v.x, 0.);
        let drag = v.press_scrollbar(pt(118., 222.)).unwrap();
        // Leaving the track while dragging must not hand the drag to another block.
        v.drag_scrollbar(drag, pt(900., 25.));
        assert_eq!(v.blocks.visible[1].pos.x, 600.);
        assert_eq!(v.blocks.visible[0].pos.x, 100.);
        v.drag_scrollbar(drag, pt(0., 222.));
        assert_eq!(v.blocks.visible[1].pos.x, 0.);
        assert!(v.press_scrollbar(pt(308., 222.)).is_some());
        assert_eq!(v.blocks.visible[1].pos.x, 600.);
        assert!(v.press_scrollbar(pt(270., 370.)).is_none());
        assert!(v.press_scrollbar(pt(175., 128.)).is_none());
        v.scroll_at(pt(202., 128.), pt(-23., 0.));
        assert_eq!(v.x, 23.);
        assert_eq!(v.blocks.caret_bottom(9, px(580.)), px(216.));
        v.blocks.visible.remove(1);
        v.drag_scrollbar(drag, pt(0., 222.));
        assert_eq!(v.blocks.visible[0].pos.x, 100.);
    }
}
