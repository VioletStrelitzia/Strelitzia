//! Reuse a decoded bitmap strike at different sizes and opacity. Its
//! bottom bearing and math-axis adjustment follow ratex-render 0.1.16,
//! Copyright (c) erweixin, MIT (tools/windows/extra-licenses.txt).
use super::{fonts::Pen, *};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use tiny_skia::{FilterQuality, PixmapPaint, Transform};
use ttf_parser::{Face, RasterGlyphImage, RasterImageFormat};
use violet_core::ClockCache;

static BYTES: AtomicUsize = AtomicUsize::new(0);
pub(super) fn cache_bytes() -> usize {
    BYTES.load(Ordering::Relaxed)
}

// The upstream data reference is immutable for the life of the process.
static FONT: LazyLock<Option<Box<Face<'static>>>> = LazyLock::new(|| {
    let data = ratex_unicode_font::emoji_font_data_ref()?;
    let index = ratex_unicode_font::emoji_font_face_index().unwrap_or(0);
    Face::parse(data.as_slice(), index).ok().map(Box::new)
});
type Key = (u16, u16);
static CACHE: LazyLock<Mutex<ClockCache<Key, Arc<Pixmap>>>> =
    LazyLock::new(|| Mutex::new(ClockCache::new(1 << 20, 64)));

fn decode(img: &RasterGlyphImage<'_>) -> Option<Pixmap> {
    let size = tiny_skia::IntSize::from_wh(img.width.into(), img.height.into())?;
    let count = usize::from(img.width) * usize::from(img.height);
    if count > 1 << 20 {
        return None;
    }
    let data = match img.format {
        RasterImageFormat::PNG => {
            // Check IHDR before reserving a surface for an embedded strike.
            let w = u32::from_be_bytes(img.data.get(16..20)?.try_into().ok()?);
            let h = u32::from_be_bytes(img.data.get(20..24)?.try_into().ok()?);
            if u64::from(w) * u64::from(h) > 1 << 20 {
                return None;
            }
            return Pixmap::decode_png(img.data).ok();
        }
        RasterImageFormat::BitmapPremulBgra32 if img.data.len() == count * 4 => {
            let mut bytes = img.data.to_vec();
            for p in bytes.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
            }
            bytes
        }
        RasterImageFormat::BitmapGray8 if img.data.len() == count => {
            let mut bytes = Vec::with_capacity(count * 4);
            for &v in img.data {
                bytes.extend_from_slice(&[v, v, v, 255]);
            }
            bytes
        }
        _ => return None,
    };
    Pixmap::from_vec(data, size)
}

pub(super) fn draw(canvas: &mut Pixmap, p: Pen<'_>, ch: char) -> bool {
    let Some(font) = FONT.as_deref() else {
        return false;
    };
    let Some(id) = font.glyph_index(ch) else {
        return false;
    };
    let strike = p.em.round().clamp(8., 256.) as u16;
    let Some(img) = font
        .glyph_raster_image(id, strike)
        .or_else(|| font.glyph_raster_image(id, u16::MAX))
    else {
        return false;
    };
    let key = (id.0, img.pixels_per_em);
    let hit = CACHE.lock().ok().and_then(|mut c| c.get(&key).cloned());
    let pixels = if let Some(p) = hit {
        p
    } else {
        let Some(pm) = decode(&img) else {
            return false;
        };
        let pm = Arc::new(pm);
        if let Ok(mut cache) = CACHE.lock() {
            cache.insert(key, pm.clone(), pm.data().len(), drop);
            BYTES.store(cache.bytes(), Ordering::Relaxed);
        }
        pm
    };
    let ppm = f32::from(img.pixels_per_em.max(1));
    let mut scale = p.em / ppm;
    let advance = f32::from(img.width) / ppm;
    if advance > 1.01 {
        scale *= 1. / advance;
    }
    let y = f32::from(img.y);
    let h = f32::from(img.height);
    let left = p.x + f32::from(img.x) * scale;
    let center = (y + h / 2.) / ppm;
    let top = p.y - (y + h) * scale
        + (center - ratex_font::get_global_metrics(0).axis_height as f32) * p.em;
    let opacity = if p.color.a.is_finite() {
        p.color.a.clamp(0., 1.)
    } else {
        1.
    };
    let paint = PixmapPaint {
        opacity,
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    canvas.draw_pixmap(
        0,
        0,
        pixels.as_ref().as_ref(),
        &paint,
        Transform::from_row(scale, 0., 0., scale, left, top),
        None,
    );
    true
}
