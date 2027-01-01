//! Exact device coordinates are part of the key. Shifting the same path
//! before scan conversion can change edge coverage through f32 rounding.
//! Blend convention follows ratex-render 0.1.16, Copyright (c) erweixin,
//! MIT (tools/windows/extra-licenses.txt).
use super::{
    fonts::{Pen, Resolved},
    *,
};
use ab_glyph::{GlyphId, OutlineCurve};
use ratex_font_loader::OutlineSourceId;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tiny_skia::{FillRule, Path, PathBuilder, Transform};
use violet_core::ClockCache;

static BYTES: AtomicUsize = AtomicUsize::new(0);
pub(super) fn cache_bytes() -> usize {
    BYTES.load(Ordering::Relaxed)
}

const BUDGET: usize = 2 << 20;
const SLOTS: usize = 2048;
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    face: OutlineSourceId,
    font: FontId,
    glyph: GlyphId,
    em: u32,
    x: u32,
    y: u32,
    ink: [u8; 4],
}

struct Mask {
    left: usize,
    top: usize,
    width: usize,
    height: usize,
    bytes: Box<[u8]>,
}
static CACHE: LazyLock<Mutex<ClockCache<Key, Arc<Mask>>>> =
    LazyLock::new(|| Mutex::new(ClockCache::new(BUDGET, SLOTS)));

impl Mask {
    fn fits(&self, dst: &Pixmap) -> bool {
        self.left + self.width <= dst.width() as usize
            && self.top + self.height <= dst.height() as usize
    }
    fn blit(&self, canvas: &mut Pixmap, ink: [u8; 4]) {
        let stride = canvas.width() as usize;
        let pixels = canvas.data_mut().as_chunks_mut::<4>().0;
        let opaque = ink[3] == 255;
        let row_bytes = if opaque { self.width } else { self.width * 4 };
        for (y, row) in self.bytes.chunks_exact(row_bytes).enumerate() {
            let start = (self.top + y) * stride + self.left;
            let dst = &mut pixels[start..start + self.width];
            if opaque {
                for (pixel, &a) in dst.iter_mut().zip(row) {
                    match a {
                        0 => (),
                        255 => *pixel = ink,
                        _ => {
                            let weight = u32::from(a);
                            for k in 0..4 {
                                pixel[k] = blend(
                                    u32::from(pixel[k]) * (255 - weight)
                                        + u32::from(ink[k]) * weight,
                                );
                            }
                        }
                    }
                }
            } else {
                for (pixel, source) in dst.iter_mut().zip(row.as_chunks::<4>().0) {
                    if source[3] == 0 {
                        continue;
                    }
                    let inv = 255 - u32::from(source[3]);
                    for k in 0..4 {
                        pixel[k] = source[k] + blend(u32::from(pixel[k]) * inv);
                    }
                }
            }
        }
    }
}
#[inline]
fn blend(value: u32) -> u8 {
    ((value + 255) >> 8) as u8
}

// Transform the control points and accumulate their enclosing box in one pass.
fn outline(curves: &[OutlineCurve], p: Pen<'_>, scale: f32) -> Option<(Path, [f32; 4])> {
    use OutlineCurve::{Cubic, Line, Quad};
    let mut builder = PathBuilder::new();
    let mut bounds = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    let mut point = |v: ab_glyph::Point| {
        let x = p.x + v.x * scale;
        let y = p.y - v.y * scale;
        bounds[0] = bounds[0].min(x);
        bounds[1] = bounds[1].min(y);
        bounds[2] = bounds[2].max(x);
        bounds[3] = bounds[3].max(y);
        (x, y)
    };
    let mut last = None::<(f32, f32)>;
    for curve in curves {
        let (a, b) = match *curve {
            Line(a, b) | Quad(a, _, b) | Cubic(a, _, _, b) => (point(a), point(b)),
        };
        if last.is_none_or(|(x, y)| (x - a.0).abs() > 0.01 || (y - a.1).abs() > 0.01) {
            if last.is_some() {
                builder.close();
            }
            builder.move_to(a.0, a.1);
        }
        match *curve {
            Line(..) => builder.line_to(b.0, b.1),
            Quad(_, c, _) => {
                let c = point(c);
                builder.quad_to(c.0, c.1, b.0, b.1)
            }
            Cubic(_, c, d, _) => {
                let c = point(c);
                let d = point(d);
                builder.cubic_to(c.0, c.1, d.0, d.1, b.0, b.1)
            }
        }
        last = Some(b);
    }
    if last.is_some() {
        builder.close();
    }
    Some((builder.finish()?, bounds))
}

pub(super) fn draw(
    canvas: &mut Pixmap,
    pen: Pen<'_>,
    font: FontId,
    face: Resolved<'_>,
    glyph: GlyphId,
) -> bool {
    let ink = rgba(pen.color);
    let key = Key {
        face: face.source,
        font,
        glyph,
        em: pen.em.to_bits(),
        x: pen.x.to_bits(),
        y: pen.y.to_bits(),
        ink: if ink[3] == 255 { [0, 0, 0, 255] } else { ink },
    };
    // A hit avoids outline lookup, path construction and another raster pass.
    // Never replay an unclipped mask on a smaller or differently cropped surface.
    let hit = CACHE
        .lock()
        .ok()
        .and_then(|mut cache| cache.get(&key).cloned());
    if let Some(mask) = hit
        && mask.fits(canvas)
    {
        mask.blit(canvas, ink);
        return true;
    }
    let Some(curves) = face.face.curves(font, face.source, glyph) else {
        return false;
    };
    let units = face.face.units_per_em().unwrap_or(1000.);
    let mut scale = pen.em / units;
    if font == FontId::EmojiFallback {
        let advance = face.face.h_advance_unscaled(glyph) / units;
        if advance > 1.01 {
            scale *= 1. / advance;
        }
    }
    let Some((path, [x, y, r, b])) = outline(&curves, pen, scale) else {
        return false;
    };
    let left = x.floor() - 1.;
    let top = y.floor() - 1.;
    let w = (r.ceil() + 1. - left).max(1.) as u32;
    let h = (b.ceil() + 1. - top).max(1.) as u32;
    let paint = paint_for_color(pen.color);
    if !(left >= 0.
        && top >= 0.
        && u64::from(left as u32) + u64::from(w) <= u64::from(canvas.width())
        && u64::from(top as u32) + u64::from(h) <= u64::from(canvas.height()))
    {
        canvas.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        return true;
    }
    let Some(mut pm) = Pixmap::new(w, h) else {
        return false;
    };
    pm.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::from_translate(-left, -top),
        None,
    );
    let bytes = if ink[3] == 255 {
        pm.data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect::<Box<[u8]>>()
    } else {
        pm.take().into_boxed_slice()
    };
    let mask = Mask {
        left: left as usize,
        top: top as usize,
        width: w as usize,
        height: h as usize,
        bytes,
    };
    mask.blit(canvas, ink);
    let size = mask.bytes.len();
    if size <= BUDGET / 4
        && let Ok(mut cache) = CACHE.lock()
    {
        cache.insert(key, Arc::new(mask), size, drop);
        BYTES.store(cache.bytes(), Ordering::Relaxed);
    }
    true
}
