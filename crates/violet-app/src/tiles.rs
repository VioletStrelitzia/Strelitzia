//! Zoom and pan reuse the base raster until the visible crop is ready.
use super::*;
use gpui::point;
use violet_editor::Bitmap;

/// Coordinates in the target raster, independent of logical display pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tile {
    pub page_size: [u32; 2],
    pub origin: [u32; 2],
    pub size: [u32; 2],
}

#[derive(Default)]
pub(super) struct Tiles {
    cached: Vec<(Tile, Bitmap)>,
    wanted: Option<Tile>,
    in_flight: Option<Cancel>,
    pub(crate) settle: Duration,
    delay: Option<gpui::Task<()>>,
}

impl Tile {
    fn visible(page: Bounds<Pixels>, view: Bounds<Pixels>, scale: f32, base: f32) -> Option<Self> {
        let visible = view.intersect(&page);
        if visible.is_empty() {
            return None;
        }
        let longest = f32::from(page.size.width.max(page.size.height));
        let viewport = f32::from(visible.size.width.max(visible.size.height));
        let density = (scale * 1.4).min(1728. / viewport).min(8192. / longest);
        if longest * density <= base * 1.05 {
            return None;
        }
        // Snap the crop outwards to reduce churn during short scrolls.
        let axis = |start: Pixels, end: Pixels, length: Pixels| {
            let page_size = (f32::from(length) * density).round().clamp(1., 8192.) as u32;
            let origin = (f32::from(start) * density) as u32 / 128 * 128;
            let limit = ((f32::from(end) * density).ceil() as u32)
                .next_multiple_of(128)
                .min(page_size);
            (page_size, origin, limit.saturating_sub(origin))
        };
        let (w, x, tw) = axis(
            visible.left() - page.left(),
            visible.right() - page.left(),
            page.size.width,
        );
        let (h, y, th) = axis(
            visible.top() - page.top(),
            visible.bottom() - page.top(),
            page.size.height,
        );
        (tw > 0 && th > 0).then_some(Self {
            page_size: [w, h],
            origin: [x, y],
            size: [tw, th],
        })
    }

    fn covers(self, wanted: Self) -> bool {
        self.page_size == wanted.page_size
            && (0..2).all(|axis| {
                self.origin[axis] <= wanted.origin[axis]
                    && self.origin[axis] + self.size[axis]
                        >= wanted.origin[axis] + wanted.size[axis]
            })
    }
    fn pad(mut self) -> Self {
        for axis in 0..2 {
            let pad = (self.size[axis] / 8)
                .min(128)
                .min(2048u32.saturating_sub(self.size[axis]) / 2);
            let end = (self.origin[axis] + self.size[axis] + pad).min(self.page_size[axis]);
            self.origin[axis] = self.origin[axis].saturating_sub(pad);
            self.size[axis] = end - self.origin[axis];
        }
        self
    }
    fn bounds(self, page: Bounds<Pixels>) -> Bounds<Pixels> {
        let sx = page.size.width / self.page_size[0] as f32;
        let sy = page.size.height / self.page_size[1] as f32;
        Bounds::new(
            page.origin + point(sx * self.origin[0] as f32, sy * self.origin[1] as f32),
            size(sx * self.size[0] as f32, sy * self.size[1] as f32),
        )
    }
}

impl Tiles {
    pub(super) fn raster_bytes(&self) -> usize {
        self.cached.iter().map(|(_, v)| v.raster_bytes()).sum()
    }
    pub fn clear(&mut self, w: &mut Window) {
        if self.cached.is_empty()
            && self.delay.is_none()
            && self.wanted.is_none()
            && self.in_flight.is_none()
        {
            return;
        }
        for (_, image) in self.cached.drain(..) {
            let _ = w.drop_image(image.image);
        }
        if let Some(stop) = self.in_flight.take() {
            stop.stop()
        }
        *self = Self::default();
    }

    fn complete(&mut self, key: Tile, token: &Cancel) -> bool {
        // A retired crop cannot take the next job's token, even at the
        // same zoom and coordinates after a tab switch.
        if !self
            .in_flight
            .as_ref()
            .is_some_and(|active| active.same_request(token))
        {
            return false;
        }
        self.in_flight = None;
        self.wanted == Some(key) && !token.stopped()
    }

    fn admit(&mut self, key: Tile, image: Bitmap, mut release: impl FnMut(Bitmap)) {
        const BUDGET: usize = 16 << 20;
        let cost = image.raster_bytes();
        if cost > BUDGET {
            return;
        }
        // One crop can be 2048² BGRA. Never keep two such crops, or a
        // small tile already contained in a newer one at the same density.
        for index in (0..self.cached.len()).rev() {
            if key.covers(self.cached[index].0) {
                release(self.cached.remove(index).1);
            }
        }
        while self.cached.len() >= 2 || self.raster_bytes() > BUDGET - cost {
            release(self.cached.remove(0).1);
        }
        self.cached.push((key, image));
    }
    pub fn ready(
        &mut self,
        key: Tile,
        token: Cancel,
        result: Result<Bitmap, String>,
        w: &mut Window,
        kind: &str,
    ) {
        if !self.complete(key, &token) {
            return;
        }
        match result {
            Ok(image) => {
                tracing::info!(
                    work_detail_bytes = image.raster_bytes(),
                    work_detail_gray_bytes =
                        Bitmap::gray_samples(&image.image).map_or(0, <[u8]>::len),
                    "Detail surface"
                );
                self.admit(key, image, |old| {
                    let _ = w.drop_image(old.image);
                });
                tracing::info!(?key, "{kind} tile ready");
            }
            Err(e) => tracing::warn!("Preview detail unavailable: {e}"),
        }
    }

    pub(super) fn paint_cached(&mut self, page: Bounds<Pixels>, w: &mut Window) -> bool {
        let Some(key) = self.wanted else { return false };
        if let Some(i) = self.cached.iter().position(|(crop, _)| *crop == key) {
            let newest = self.cached.len() - 1;
            self.cached.swap(i, newest);
            let rect = key.bounds(page);
            let _ = w.paint_image(
                rect,
                rect,
                Default::default(),
                self.cached[newest].1.image.clone(),
                0,
                false,
            );
            return true;
        }
        false
    }

    pub fn paint(
        &mut self,
        page: Bounds<Pixels>,
        view: Bounds<Pixels>,
        base: f32,
        w: &mut Window,
        cx: &mut Context<Violet>,
        start: impl FnOnce(&mut Violet, Tile) + 'static,
    ) {
        let wanted = Tile::visible(page, view, w.scale_factor(), base).map(|key| {
            // Reuse an overscanned crop while the viewport moves inside it, even across snap buckets.
            if let Some((cover, _)) = self.cached.iter().rev().find(|(old, _)| old.covers(key)) {
                return *cover;
            }
            if let Some(cover) = self.wanted.filter(|prior| prior.covers(key)) {
                return cover;
            }
            key.pad()
        });
        if self.wanted != wanted {
            self.delay = None;
            if let Some(stop) = &self.in_flight {
                stop.stop()
            }
            self.wanted = wanted;
        }
        let Some(key) = wanted else { return };
        if self.paint_cached(page, w) {
            return;
        }
        // A snapped crop can change while scrolling within a zoomed page.
        // Keep overlapping pixels at the same density sharp until the new
        // crop arrives. A zoom change must never rescale an old tile.
        if let Some((old, image)) = self.cached.iter().rev().find(|(old, _)| {
            old.page_size == key.page_size && !old.bounds(page).intersect(&view).is_empty()
        }) {
            let rect = old.bounds(page);
            let _ = w.paint_image(
                rect,
                rect,
                Default::default(),
                image.image.clone(),
                0,
                false,
            );
        }
        if self.in_flight.is_some() || self.delay.is_some() {
            return;
        }
        let wait = cx.background_executor().timer(if self.settle.is_zero() {
            Duration::from_millis(90)
        } else {
            self.settle
        });
        self.delay = Some(cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |v, _| start(v, key));
        }));
    }

    pub fn submit(
        &mut self,
        key: Tile,
        jobs: &Jobs,
        render: impl FnOnce(Cancel) -> Event + Send + 'static,
    ) {
        if self.wanted != Some(key) || self.in_flight.is_some() {
            return;
        }
        let stop = Cancel::default();
        self.in_flight = Some(stop.clone());
        if !jobs.submit(false, move |events| {
            let _ = events.send_blocking(render(stop));
        }) {
            self.in_flight = None;
            self.wanted = None;
        }
    }
}

#[test]
fn overscan_reuses_a_small_pan_without_changing_density_or_escaping_the_page() {
    let center = Tile {
        page_size: [4000, 5000],
        origin: [512, 256],
        size: [1280, 1536],
    };
    let padded = center.pad();
    assert!(padded.covers(Tile {
        origin: [640, 256],
        ..center
    }));
    assert!(!padded.covers(Tile {
        page_size: [4200, 5200],
        ..center
    }));
    let edge = Tile {
        page_size: [2100, 2048],
        origin: [52, 0],
        size: [2048, 2048],
    };
    assert_eq!(edge, edge.pad());
}

#[test]
fn cancelled_crops_cannot_retire_a_new_request_for_the_same_coordinates() {
    let key = Tile {
        page_size: [900, 1400],
        origin: [0, 0],
        size: [210, 225],
    };
    let old = Cancel::default();
    old.stop();
    let next = Cancel::default();
    let mut tiles = Tiles {
        wanted: Some(key),
        in_flight: Some(next.clone()),
        ..Default::default()
    };
    assert!(!tiles.complete(key, &old));
    assert!(tiles.complete(key, &next));
    assert!(!tiles.complete(key, &next));
    tiles.in_flight = Some(old.clone());
    assert!(!tiles.complete(key, &old));
    assert!(tiles.in_flight.is_none());
}

#[test]
fn crop_budget_removes_covered_pixels_and_caps_large_pairs() {
    let bitmap = |s: u32| Bitmap::from_bgra8(s, s, vec![255; 4 * s as usize * s as usize]).unwrap();
    let mut tiles = Tiles::default();
    let key = Tile {
        page_size: [6144, 6144],
        origin: [512, 512],
        size: [32, 32],
    };
    let mut dropped = 0;
    tiles.admit(key, bitmap(32), |_| dropped += 1);
    let large = Tile {
        size: [1536, 1536],
        ..key
    };
    let image = bitmap(1536);
    tiles.admit(large, image.clone(), |_| dropped += 1);
    assert_eq!(dropped, 1);
    tiles.admit(
        Tile {
            origin: [2048, 2048],
            ..large
        },
        image,
        |_| dropped += 1,
    );
    assert_eq!(dropped, 2);
    assert_eq!(tiles.raster_bytes(), 4 * 1536 * 1536);
}
