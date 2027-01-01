//! A sliding window of base rasters. Only the focused page owns a text layer
//! and high-resolution tiles. Coordinates are relative to the viewport center.
use super::*;

use std::sync::atomic::{AtomicBool, Ordering};
use violet_reader::viewport::GAP;

pub(super) struct Fetch {
    request: u64,
    page: usize,
    visible: Arc<AtomicBool>,
}

#[derive(Default)]
pub(super) struct Flow {
    nearby: [Option<Rendered>; 2],
    failed: [Option<String>; 2],
    view: Bounds<Pixels>,
    deferred: f32,
}

fn side(down: bool) -> usize {
    usize::from(down)
}
fn sign(down: bool) -> f32 {
    if down { 1. } else { -1. }
}

pub(super) fn dimensions(image: &Rendered, view: Bounds<Pixels>, zoom: f32) -> gpui::Size<Pixels> {
    let b = &image.image;
    let [width, height] = violet_reader::viewport::dimensions(
        [b.w, b.h],
        [view.size.width.into(), view.size.height.into()],
        zoom,
    );
    size(px(width), px(height))
}

impl Flow {
    pub(super) fn images(&mut self) -> impl Iterator<Item = &mut Rendered> {
        self.nearby.iter_mut().flatten()
    }
    pub(super) fn drop_textures(&mut self, w: &mut Window) {
        for r in self.nearby.iter_mut().flatten() {
            r.image.cool(w);
        }
    }
    pub(super) fn upload_bytes(&self) -> usize {
        self.nearby
            .iter()
            .flatten()
            .map(|r| r.image.upload_bytes())
            .sum()
    }
    pub(super) fn bytes(&self) -> usize {
        self.nearby
            .iter()
            .flatten()
            .map(|r| r.image.raster_bytes())
            .sum()
    }
    pub(super) fn clear(&mut self, w: &mut Window) {
        for r in self.nearby.iter_mut().filter_map(Option::take) {
            r.image.release(w);
        }
        *self = Self::default();
    }
}

impl Preview {
    // Keep the exact visible spread for an instant return to this tab, but
    // don't pin offscreen pages and high-resolution zoom tiles in the GPU.
    pub(super) fn trim_offscreen(&mut self, w: &mut Window) {
        self.tiles.clear(w);
        self.flow.deferred = 0.;
        for down in [false, true] {
            if self
                .adjacent_rect(down)
                .is_some_and(|r| r.intersect(&self.flow.view).is_empty())
                && let Some(old) = self.flow.nearby[side(down)].take()
            {
                old.image.release(w);
            }
        }
    }

    fn neighbor(&self, down: bool) -> Option<usize> {
        let n = if down { self.page + 1 } else { self.page - 1 };
        (1..=self.pdf.as_ref()?.pages).contains(&n).then_some(n)
    }

    fn soon(&self, down: bool, now: Instant) -> bool {
        if self.flow.deferred * sign(down) < 0. {
            return true;
        }
        if self.flow.view.is_empty() || self.bounds.is_empty() {
            return false;
        }
        let gap = if down {
            self.bounds.bottom() - self.flow.view.bottom()
        } else {
            self.flow.view.top() - self.bounds.top()
        };
        self.motion.approaching(down, f32::from(gap) + GAP, now)
    }

    fn adjacent_rect(&self, down: bool) -> Option<Bounds<Pixels>> {
        let image = self.flow.nearby[side(down)].as_ref()?;
        let dims = dimensions(image, self.flow.view, self.zoom);
        let x = (self.flow.view.size.width - dims.width) * 0.5;
        let left = self.flow.view.left() + x + self.scroll.x.clamp(x.min(px(0.)), (-x).max(px(0.)));
        let top = if down {
            self.bounds.bottom() + px(GAP)
        } else {
            self.bounds.top() - px(GAP) - dims.height
        };
        Some(Bounds::new(point(left, top), dims))
    }

    pub(super) fn paint_neighbors(&mut self, notes: Option<&reading::Notes>, w: &mut Window) {
        for down in [false, true] {
            let Some(rect) = self.adjacent_rect(down) else {
                continue;
            };
            if rect.intersect(&self.flow.view).is_empty() {
                continue;
            }
            let image = self.flow.nearby[side(down)]
                .as_mut()
                .unwrap()
                .image
                .display();
            let _ = w.paint_image(
                rect,
                rect,
                Default::default(),
                image.image.clone(),
                0,
                false,
            );
            if let Some(notes) = notes {
                annotations::paint(
                    self.neighbor(down).unwrap() - 1,
                    &Default::default(),
                    notes,
                    rect,
                    self.flow.view,
                    w,
                );
            }
        }
    }

    // At the document ends keep a small margin. Never scroll into a missing
    // raster while the worker is catching up.
    fn limit(&self, down: bool, height: Pixels) -> Pixels {
        if self.flow.nearby[side(down)].is_some() {
            height * 0.5 + px(GAP * 0.5)
        } else {
            ((height - self.flow.view.size.height) * 0.5 + px(GAP)).max(px(0.))
        }
    }

    pub(super) fn layout_flow(&mut self, view: Bounds<Pixels>, height: Pixels) {
        self.flow.view = view;
        // A click can focus a page away from the middle of the viewport.
        // Keep both pages stationary during selection.
        let extent = |down| {
            if self.flow.nearby[side(down)].is_some()
                || (self.flow.failed[side(down)].is_none() && self.neighbor(down).is_some())
            {
                // Reopening at a page seam may need the neighbor later.
                // Do not snap an already valid offset back to page center.
                (view.size.height + height) * 0.5
            } else {
                self.limit(down, height)
            }
        };
        self.scroll.y = self.scroll.y.clamp(-extent(true), extent(false));
    }
}

impl Violet {
    // At most one speculative job, even if navigation invalidates it.
    pub(super) fn prefetch_pdf(&mut self) {
        let Some(p) = &self.tex.preview else { return };
        if p.hidden || !p.continuous || !p.ready() || self.tex.fetching.is_some() {
            return;
        }
        let prefer = if p.flow.deferred == 0. {
            p.motion
                .direction(Instant::now())
                .unwrap_or(p.scroll.y <= px(0.))
        } else {
            p.flow.deferred < 0.
        };
        for down in [prefer, !prefer] {
            let Some(page) = p.neighbor(down) else {
                continue;
            };
            if p.flow.nearby[side(down)].is_some() || p.flow.failed[side(down)].is_some() {
                continue;
            }
            let edge = p
                .motion
                .base(p.viewport, p.dpi, p.zoom, true, Instant::now());
            let pdf = p.pdf.clone().unwrap();
            let id = self.tex.request;
            let token = p.render_token.clone();
            let visible = Arc::new(AtomicBool::new(p.soon(down, Instant::now())));
            let demand = visible.clone();
            let submitted = self.jobs.submit(false, move |out| {
                let started = Instant::now();
                // Still signal completion so the next page can prefetch.
                let result = if token.stopped() {
                    Err(String::new())
                } else {
                    let cold = !demand.load(Ordering::Relaxed);
                    let mut result = pdf.render(page, edge, cold, &token);
                    if !token.stopped()
                        && demand.load(Ordering::Relaxed)
                        && let Ok(image) = &mut result
                    {
                        image.image.prepare();
                        tracing::info!(work_ready_neighbors = 1, "PDF neighbor upload-ready");
                    }
                    result.map_err(|e| e.to_string())
                };
                let _ = out.send_blocking(Event::Typeset(Update::Neighbor(
                    id,
                    page,
                    started.elapsed(),
                    result,
                )));
            });
            self.tex.fetching = submitted.then_some(Fetch {
                request: id,
                page,
                visible,
            });
            break;
        }
    }

    pub(super) fn neighbor_ready(
        &mut self,
        id: u64,
        page: usize,
        elapsed: Duration,
        result: Result<Rendered, String>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .tex
            .fetching
            .as_ref()
            .is_some_and(|job| job.request == id && job.page == page)
        {
            return;
        }
        self.tex.fetching = None;
        if let Some(p) = &mut self.tex.preview
            && !p.hidden
            && p.continuous
            && p.ready()
            && self.tex.request == id
            && p.page.abs_diff(page) == 1
        {
            let down = page > p.page;
            match result {
                Ok(image) => {
                    tracing::info!(
                        page,
                        work_prefetch_bytes = image.image.raster_bytes(),
                        decode_us = elapsed.as_micros() as u64,
                        "PDF neighbor"
                    );
                    image.access(p.revision.map_or(0, |r| r.0), page, false);
                    p.motion.finished(elapsed);
                    p.flow.nearby[side(down)] = Some(image)
                }
                Err(e) => p.flow.failed[side(down)] = Some(e),
            }
            if p.flow.deferred * sign(down) < 0. {
                let delta = std::mem::take(&mut p.flow.deferred);
                self.scroll_pdf(delta, w);
                cx.notify();
            } else if p
                .adjacent_rect(down)
                .is_some_and(|r| !r.intersect(&p.flow.view).is_empty())
            {
                if let Some(cache) = &self.chrome {
                    cache.scrolled(cx)
                } else {
                    cx.notify()
                }
            }
        }
        self.prefetch_pdf();
    }

    // Rebase the origin without moving the paper on screen.
    fn focus_neighbor(&mut self, down: bool, w: &mut Window) {
        let Some(p) = &mut self.tex.preview else {
            return;
        };
        let Some(rect) = p.adjacent_rect(down) else {
            return;
        };
        let next = p.flow.nearby[side(down)].take().unwrap();
        next.access(
            p.revision.map_or(0, |r| r.0),
            p.neighbor(down).unwrap(),
            true,
        );
        if let Some(old) = p.flow.nearby[side(!down)].take() {
            old.image.release(w);
        }
        p.flow.nearby[side(!down)] = p.bitmap.replace(next);
        p.flow.failed = Default::default();
        p.flow.deferred = 0.;
        p.tiles.clear(w);
        p.render_token.stop();
        p.render_token = Cancel::default();
        p.page = p.neighbor(down).unwrap();
        p.bounds = rect;
        p.scroll = rect.center() - p.flow.view.center();
        p.marker = None;
        p.region = Default::default();
        p.text.reset();
        self.tex.request += 1;
        if let Some(r) = self
            .docs
            .get_mut(&p.source)
            .and_then(|d| d.reading.as_mut())
        {
            r.unit = p.page - 1;
        }
        if p.text.enabled {
            self.load_text();
        }
        self.prefetch_pdf();
    }

    pub(super) fn step_cached(&mut self, down: bool, w: &mut Window) -> bool {
        let Some(p) = &self.tex.preview else {
            return false;
        };
        if !p.ready() || p.flow.nearby[side(down)].is_none() {
            return false;
        }
        self.focus_neighbor(down, w);
        let p = self.tex.preview.as_mut().unwrap();
        p.bounds.origin -= p.scroll;
        p.scroll = Default::default();
        true
    }

    pub(super) fn focus_at(&mut self, pos: Point<Pixels>, w: &mut Window) {
        let Some(p) = &self.tex.preview else { return };
        if !p.continuous || !p.ready() {
            return;
        }
        for down in [false, true] {
            if p.adjacent_rect(down)
                .is_some_and(|rect| rect.contains(&pos))
            {
                self.focus_neighbor(down, w);
                return;
            }
        }
    }

    pub(crate) fn scroll_pdf(&mut self, delta: f32, w: &mut Window) {
        let Some(p) = &mut self.tex.preview else {
            return;
        };
        if !p.ready() || delta == 0. || p.flow.view.is_empty() {
            return;
        }
        let now = Instant::now();
        p.motion.sample(delta, now);
        let down = delta < 0.;
        if let Some(job) = self.tex.fetching.as_ref()
            && job.request == self.tex.request
            && Some(job.page) == p.neighbor(down)
            && p.soon(down, now)
        {
            job.visible.store(true, Ordering::Relaxed);
        }
        let height = p.bounds.size.height;
        let queued = if p.flow.deferred * delta > 0. {
            p.flow.deferred
        } else {
            0.
        };
        let target = p.scroll.y + px(delta);
        let limit = p.limit(down, height).max(p.scroll.y * -sign(down));
        p.flow.deferred = 0.;
        if target * -sign(down) <= limit {
            p.scroll.y = target;
        } else if p.flow.nearby[side(down)].is_some() {
            let other = p.flow.nearby[side(down)].as_ref().unwrap();
            let stride = (height + dimensions(other, p.flow.view, p.zoom).height) * 0.5 + px(GAP);
            // Bound large wheel events to one available page.
            let amount = (target * -sign(down)).min(stride);
            let previous = p.scroll.y;
            p.scroll.y = amount * -sign(down);
            p.bounds.origin.y += p.scroll.y - previous;
            self.focus_neighbor(down, w);
            return;
        } else {
            p.scroll.y = limit * -sign(down);
            if let Some(reason) = &p.flow.failed[side(down)] {
                self.message = reason.clone();
            } else if p.neighbor(down).is_some() {
                let max = f32::from(p.flow.view.size.height);
                p.flow.deferred = (queued + f32::from(target - p.scroll.y)).clamp(-max, max);
            }
        }
        p.bounds.origin.y = p.flow.view.center().y - height * 0.5 + p.scroll.y;
        self.prefetch_pdf();
    }

    pub(crate) fn pdf_screen(&mut self, down: bool, w: &mut Window) -> bool {
        let Some(p) = &self.tex.preview else {
            return false;
        };
        if !p.continuous {
            return false;
        }
        self.scroll_pdf(-sign(down) * f32::from(p.flow.view.size.height) * 0.88, w);
        true
    }
}
