//! Image and PDF regions share one coordinate space and painting rule.
use super::*;
use gpui::{ContentMask, fill, point, rgba};

#[derive(Default)]
pub(crate) struct Region {
    start: (f32, f32),
    end: (f32, f32),
}

impl Region {
    pub(crate) fn drag(&mut self, pos: (f32, f32), start: bool) {
        if start {
            self.start = pos;
        }
        self.end = pos;
    }
    pub(crate) fn click(&self) -> Option<(f32, f32)> {
        let (x, y) = self.start;
        ((x - self.end.0).abs() < 0.003 && (y - self.end.1).abs() < 0.003).then_some((x, y))
    }
    pub(crate) fn rect(&self) -> Option<[f32; 4]> {
        let (x, y) = self.start;
        let (a, b) = self.end;
        ((x - a).abs() > 0.001 && (y - b).abs() > 0.001).then_some([
            x.min(a),
            y.min(b),
            x.max(a),
            y.max(b),
        ])
    }
}

fn project(page: Bounds<Pixels>, [x, y, right, bottom]: [f32; 4]) -> Bounds<Pixels> {
    let start = page.origin + point(page.size.width * x, page.size.height * y);
    Bounds::new(
        start,
        size(
            page.size.width * (right - x),
            page.size.height * (bottom - y),
        ),
    )
}

pub(crate) fn mark(
    page: Bounds<Pixels>,
    clip: Bounds<Pixels>,
    b: [f32; 4],
    note: &Note,
    w: &mut Window,
) {
    let rect = project(page, b);
    if !clip.intersects(&rect) {
        return;
    }
    w.paint_quad(fill(rect, rgba(note.tint() << 8 | 0x65)));
    if !note.comment.is_empty() {
        w.paint_quad(fill(
            Bounds::new(
                point(rect.left(), rect.bottom() - px(2.)),
                size(rect.size.width, px(2.)),
            ),
            rgba(note.tint() << 8 | 0xdf),
        ));
    }
}

impl Region {
    pub(crate) fn paint(&self, page: Bounds<Pixels>, w: &mut Window) {
        if let Some(b) = self.rect() {
            w.paint_quad(fill(project(page, b), rgba(0x528de860)));
        }
    }
}

impl Reading {
    pub(crate) fn paint_images(&self, view: &Viewport, w: &mut Window) {
        let notes = self.notes.on(self.unit);
        if self.image.is_none() && notes.is_empty() {
            return;
        }
        let clip = view.bounds;
        w.with_content_mask(Some(ContentMask { bounds: clip }), |w| {
            for (at, page) in view.book_images() {
                let start = notes.partition_point(|n| n.start() < at);
                for n in notes[start..].iter().take_while(|n| n.start() == at) {
                    if let Anchor::Image { rect, .. } = n.anchor {
                        mark(page, clip, rect, n, w);
                    }
                }
                if let Some((pos, region)) = &self.image
                    && *pos == at
                {
                    region.paint(page, w);
                }
            }
        });
    }
}

impl Violet {
    pub(crate) fn select_illustration(
        &mut self,
        i: usize,
        pos: Point<Pixels>,
        start: bool,
    ) -> bool {
        let Some(p) = self.panes.get_mut(i) else {
            return false;
        };
        let Some(r) = self.docs.get_mut(&p.path).and_then(|d| d.reading.as_mut()) else {
            return false;
        };
        if start {
            r.image = None;
        }
        let Some((at, page)) = p.view.book_images().find(|(at, rect)| {
            if start {
                rect.contains(&pos)
            } else {
                r.image.as_ref().is_some_and(|s| s.0 == *at)
            }
        }) else {
            return false;
        };
        let local = pos - page.origin;
        let x = (local.x / page.size.width).clamp(0., 1.);
        let y = (local.y / page.size.height).clamp(0., 1.);
        let (_, region) = r.image.get_or_insert_with(|| (at, Region::default()));
        region.drag((x, y), start);
        if start {
            self.drag = Some(Drag::Illustration(i));
            p.sel = vec![Selection::at(at)];
            p.highlight = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reverse_drag_tracks_zoom_and_page_offset() {
        let mut area = Region::default();
        area.drag((0.75, 0.5), true);
        assert!(area.rect().is_none());
        area.drag((0.25, 0.375), false);
        for scale in [1., 1.25, 2., 4.] {
            let page = Bounds::new(
                point(px(14.), px(-80.)),
                size(px(800. * scale), px(1200. * scale)),
            );
            let bounds = project(page, area.rect().unwrap());
            assert_eq!(bounds.left(), px(14. + 200. * scale));
            assert_eq!(bounds.bottom(), px(-80. + 600. * scale));
        }
    }
}
