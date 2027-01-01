//! Page geometry in logical pixels. Raster quality never changes the reading scale.
use std::time::{Duration, Instant};

pub const BASE_EDGE: u32 = 1200;
pub const RETURN_BYTES: usize = 8 << 20;
pub const RETURN_BOOKS: usize = 2;
pub const GAP: f32 = 12.;

pub fn dimensions(image: [f32; 2], view: [f32; 2], zoom: f32) -> [f32; 2] {
    let scale = ((view[0] - 24.) / image[0])
        .min((view[1] - 24.) / image[1])
        .max(0.01)
        * zoom;
    image.map(|s| s * scale)
}

#[derive(Clone, Copy, Debug)]
pub struct PageView {
    pub page: usize,
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
    pub text: bool,
}

/// Intent is local to a pane. The elapsed time includes scheduling and decoding.
#[derive(Default)]
pub struct Motion {
    last: Option<Instant>,
    speed: f32,
    render_ms: f32,
}

impl Motion {
    pub fn sample(&mut self, delta: f32, now: Instant) {
        let elapsed = self
            .last
            .map(|last| now.saturating_duration_since(last).as_secs_f32() * 1000.)
            .unwrap_or(250.);
        self.last = Some(now);
        let instant = delta / elapsed.clamp(5., 64.);
        self.speed = if elapsed > 160. || self.speed.signum() != instant.signum() {
            instant
        } else {
            self.speed * 0.6 + instant * 0.4
        };
    }

    pub fn finished(&mut self, elapsed: Duration) {
        let n = (elapsed.as_secs_f32() * 1000.).clamp(2., 500.);
        self.render_ms = if self.render_ms == 0. {
            n
        } else {
            self.render_ms * 0.75 + n * 0.25
        };
    }

    pub fn direction(&self, now: Instant) -> Option<bool> {
        self.last
            .filter(|last| now.saturating_duration_since(*last) < Duration::from_millis(180))
            .map(|_| self.speed < 0.)
    }

    pub fn fast(&self, now: Instant, height: f32) -> bool {
        self.direction(now).is_some()
            && height > 0.
            && self.speed.abs() * self.render_ms.max(48.) > height * 0.28
    }

    /// A near seam on the direction of travel may become visible before
    /// the current decode finishes. Other speculative pages stay cold.
    pub fn approaching(&self, down: bool, gap: f32, now: Instant) -> bool {
        self.direction(now) == Some(down)
            && gap.is_finite()
            && gap <= self.speed.abs() * self.render_ms.clamp(35., 120.) + 32.
    }

    pub fn settle(&self, now: Instant, height: f32) -> Duration {
        if self.fast(now, height) {
            Duration::from_millis(135)
        } else {
            Duration::from_millis(58)
        }
    }

    pub fn base(
        &self,
        viewport: [f32; 2],
        dpi: f32,
        zoom: f32,
        speculative: bool,
        now: Instant,
    ) -> u32 {
        if viewport.iter().any(|v| *v < 1.) || !dpi.is_finite() {
            return BASE_EDGE;
        }
        let moving = speculative && self.fast(now, viewport[1]);
        let longest = viewport[0].max(viewport[1]).min(viewport[1] * 1.45);
        let demand = longest * dpi * zoom.clamp(0.8, 1.25);
        // Reserve detail resolution for tiles. Never downgrade an existing visible raster.
        if moving {
            (demand.ceil() as u32).clamp(800, 1024)
        } else {
            (demand.mul_add(1.1, 0.) as u32)
                .next_multiple_of(64)
                .clamp(1024, 1536)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn motion_flips_without_hysteresis_and_recovers_quality() {
        let t = Instant::now();
        let mut m = Motion::default();
        assert_eq!(m.base([0., 0.], 1., 1., false, t), 1200);
        m.finished(Duration::from_millis(74));
        m.sample(-600., t);
        assert!(m.fast(t, 850.));
        assert!(m.base([970., 850.], 2., 1., true, t) <= 1024);
        m.sample(130., t + Duration::from_millis(8));
        assert_eq!(m.direction(t + Duration::from_millis(10)), Some(false));
        let later = t + Duration::from_millis(320);
        assert_eq!(m.direction(later), None);
        assert_eq!(m.base([970., 850.], 2., 1., true, later), 1536);
    }
    #[test]
    fn only_a_nearby_page_in_the_current_direction_is_promoted() {
        let t = Instant::now();
        let mut m = Motion::default();
        assert!(!m.approaching(true, 0., t));
        m.finished(Duration::from_millis(48));
        m.sample(-64., t);
        assert!(m.approaching(true, 78., t));
        assert!(!m.approaching(false, 0., t));
        assert!(!m.approaching(true, 140., t));
        assert!(!m.approaching(true, 5., t + Duration::from_millis(220)));
        m.sample(64., t + Duration::from_millis(12));
        assert!(!m.approaching(true, 1., t + Duration::from_millis(13)));
    }
    #[test]
    fn normalized_location_survives_raster_scale() {
        assert_eq!(
            dimensions([800., 1200.], [600., 840.], 1.25),
            dimensions([1600., 2400.], [600., 840.], 1.25)
        );
    }
}
