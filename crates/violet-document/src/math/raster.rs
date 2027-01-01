//! Draw the RaTeX 0.1.16 display list directly into a bounded transparent
//! surface. Preserve its positioning, quantization and fallback conventions.
//! Portions adapted from ratex-render, Copyright (c) erweixin, MIT.
//! See THIRD_PARTY_NOTICES.md and tools/windows/extra-licenses.txt.
mod emoji;
mod fonts;
mod mask;
mod shapes;

use super::{Color, DisplayItem, DisplayList};
use ratex_font::FontId;
use tiny_skia::{Paint, Pixmap};

pub(super) const MAX_PIXELS: u64 = 16 << 20;
pub(super) struct Options {
    pub font_size: f32,
    pub padding: f32,
    pub device_pixel_ratio: f32,
}
impl Options {
    fn dimensions(&self, list: &DisplayList, limit: u64, h: f64) -> Result<(u32, u32), String> {
        if !list.height.is_finite()
            || !list.depth.is_finite()
            || !list.width.is_finite()
            || !h.is_finite()
            || h < 0.
            || list.width < 0.
            || !self.font_size.is_finite()
            || self.font_size <= 0.
            || !self.padding.is_finite()
            || self.padding < 0.
            || !(0.01..=16.).contains(&self.device_pixel_ratio)
        {
            return Err("Invalid formula dimensions".into());
        }
        let em = self.font_size * self.device_pixel_ratio;
        let pad = self.padding * self.device_pixel_ratio;
        let pixels = |v: f64| (v as f32 * em + 2. * pad).ceil();
        let w = pixels(list.width);
        let h = pixels(h);
        let size = ((w as u32).max(1), (h as u32).max(1));
        if !w.is_finite()
            || !h.is_finite()
            || u64::from(size.0) * u64::from(size.1) > MAX_PIXELS.min(limit)
        {
            return Err("Formula pixel limit exceeded".into());
        }
        Ok(size)
    }
}

fn rgba(c: &Color) -> [u8; 4] {
    [
        (c.r * 255.) as u8,
        (c.g * 255.) as u8,
        (c.b * 255.) as u8,
        (c.a.clamp(0., 1.) * 255.).round() as u8,
    ]
}
fn paint_for_color(c: &Color) -> Paint<'static> {
    let mut paint = Paint::default();
    let [r, g, b, a] = rgba(c);
    paint.set_color_rgba8(r, g, b, a);
    paint
}

pub(super) fn paint(
    list: &DisplayList,
    o: &Options,
    limit: u64,
    edges: (f64, f64),
) -> Result<(u32, u32, Vec<u8>), String> {
    let (width, height) = o.dimensions(list, limit, edges.0 + edges.1)?;
    let shift = edges.0 - list.height;
    let loaded = ratex_font_loader::load_fonts_for_items_parsed("", &list.items)?;
    let faces = fonts::Faces::new(&loaded);
    let mut canvas = Pixmap::new(width, height).ok_or("Invalid formula surface")?;
    let ratio = o.device_pixel_ratio;
    let em = o.font_size * ratio;
    let pad = o.padding * ratio;
    let coord = |v: f64| v as f32 * em + pad;
    for item in &list.items {
        match *item {
            DisplayItem::GlyphPath {
                x,
                y,
                scale,
                ref font,
                char_code,
                ref color,
            } => {
                let id = FontId::parse(font).unwrap_or(FontId::MainRegular);
                let pen = fonts::Pen {
                    x: coord(x),
                    y: coord(y + shift),
                    em: em * scale as f32,
                    color,
                };
                faces.draw(&mut canvas, pen, id, char_code)?;
            }
            DisplayItem::Line {
                x,
                y,
                width,
                thickness,
                ref color,
                dashed,
            } => shapes::render_line(
                &mut canvas,
                coord(x),
                coord(y + shift),
                width as f32 * em,
                thickness as f32 * em,
                color,
                dashed,
            ),
            DisplayItem::Rect {
                x,
                y,
                width,
                height,
                ref color,
            } => shapes::render_rect(
                &mut canvas,
                coord(x),
                coord(y + shift),
                width as f32 * em,
                height as f32 * em,
                color,
            ),
            DisplayItem::Path {
                x,
                y,
                ref commands,
                fill,
                ref color,
            } => shapes::path(
                &mut canvas,
                (coord(x), coord(y + shift)),
                commands,
                fill,
                color,
                em,
                1.5 * ratio,
            ),
        }
    }
    // Preserve upstream rounding on antialiased edges. The canvas is
    // already zero-initialized, so neither clear nor clone the image.
    let mut pixels = canvas.take();
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a != 0 && a != 255 {
            let scale = f64::from(a) / 255.;
            for v in &mut px[..3] {
                *v = (f64::from(*v) / scale + 0.5) as u8
            }
        }
    }
    Ok((width, height, pixels))
}

pub(super) fn cache_bytes() -> usize {
    mask::cache_bytes() + emoji::cache_bytes()
}

#[cfg(test)]
mod tests;
