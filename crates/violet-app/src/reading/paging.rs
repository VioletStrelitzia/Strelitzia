//! One continuous wheel gesture may cross at most one chapter boundary.
use super::*;
use gpui::point;

#[derive(Default)]
pub(crate) struct Wheel {
    last: Option<Instant>,
    distance: f32,
    turned: bool,
}

impl Wheel {
    pub fn turn(&mut self, delta: f32, at_edge: bool, now: Instant) -> bool {
        if self
            .last
            .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(220))
            || self.distance * delta < 0.
        {
            self.turned = false;
            self.distance = 0.;
        }
        self.last = Some(now);
        if self.turned || !at_edge || delta == 0. {
            if !self.turned {
                self.distance = 0.;
            }
            return false;
        }
        self.distance += delta;
        self.turned = self.distance.abs() >= 48.;
        self.turned
    }
}

impl Violet {
    fn book_step(&mut self, down: bool) {
        let Some(r) = self.reading() else { return };
        let Some(b) = r.book.as_ref() else { return };
        let next = if down {
            r.unit + 1
        } else {
            r.unit.saturating_sub(1)
        };
        if r.busy() || next == r.unit || next >= b.sections() {
            return;
        }
        self.visit_chapter(
            next,
            Destination {
                at_end: !down,
                ..Default::default()
            },
        );
    }

    pub(crate) fn book_wheel(&mut self, i: usize, delta: Pixels) -> bool {
        if i != self.active || delta == px(0.) {
            return false;
        }
        let p = &self.panes[i];
        let Some(r) = self.docs.get_mut(&p.path).and_then(|d| d.reading.as_mut()) else {
            return false;
        };
        let down = delta < px(0.);
        if r.wheel
            .turn(delta.into(), p.view.at_vertical_edge(down), Instant::now())
        {
            self.book_step(down);
            return true;
        }
        false
    }

    pub(crate) fn reading_key(&mut self, key: &str, w: &mut Window) -> bool {
        if !matches!(key, "left" | "right" | "pageup" | "pagedown" | "space")
            || self.reading().is_none()
        {
            return false;
        }
        let down = matches!(key, "right" | "pagedown" | "space");
        if tex::is_pdf(&self.pane().path) {
            if !matches!(key, "left" | "right") && self.pdf_screen(down, w) {
                return true;
            }
            self.pdf_command(if down { "pdf-next" } else { "pdf-prev" }, w);
        } else if matches!(key, "left" | "right") {
            self.turn_chapter(down);
        } else if self.pane().view.at_vertical_edge(down) {
            self.book_step(down);
        } else {
            let step = self.pane().view.bounds.size.height * 0.9;
            self.pane_mut()
                .view
                .scroll(point(px(0.), if down { -step } else { step }));
        }
        true
    }
}

#[test]
fn no_runaway_page_turns_during_inertial_scrolling() {
    let mut wheel = Wheel::default();
    let now = Instant::now();
    assert!(!wheel.turn(-32., false, now));
    assert!(!wheel.turn(-32., true, now));
    assert!(wheel.turn(-32., true, now));
    assert!(!wheel.turn(-200., true, now));
    assert!(wheel.turn(55., true, now));
    assert!(wheel.turn(100., true, now + Duration::from_millis(240)));
}
