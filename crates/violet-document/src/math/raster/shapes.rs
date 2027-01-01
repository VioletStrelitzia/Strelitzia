//! Lines and rectangles adapted from ratex-render 0.1.16.
//! Copyright (c) erweixin. MIT notice in tools/windows/extra-licenses.txt.
use super::*;
use ratex_types::path_command::PathCommand;
use tiny_skia::{FillRule, PathBuilder, Stroke, Transform};

pub(super) fn render_line(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    width: f32,
    thickness: f32,
    color: &Color,
    dashed: bool,
) {
    let t = thickness.max(1.0);
    let paint = paint_for_color(color);

    if dashed {
        // Work in f64 before adding coordinates: f32 accumulation can stop
        // progressing on long lines placed far outside a small viewport.
        let (x, y, width, t) = (f64::from(x), f64::from(y), f64::from(width), f64::from(t));
        if !x.is_finite() || !y.is_finite() || !width.is_finite() || !t.is_finite() || width <= 0.0
        {
            return;
        }
        let dash = 4.0 * t;
        let period = 2.0 * dash;
        let end = x + width;
        let left = x.max(0.0);
        // Existing rendering gives partial tail dashes a two-pixel minimum.
        let right = (end + 2.0).min(f64::from(pixmap.width()));
        let top = (y - t / 2.0).max(0.0);
        let bottom = (y + t / 2.0).min(f64::from(pixmap.height()));
        if left >= right || top >= bottom {
            return;
        }
        // Jump directly to the dash period intersecting the visible left edge.
        // Keep the phase relative to the original line, never the clipped edge.
        let first = left - (left - x).rem_euclid(period);
        let count = ((right - first) / period).ceil() as usize;
        // At least eight pixels per period; iteration is bounded by the viewport
        // width even when the original line spans billions of em.
        for i in 0..count {
            let start = first + i as f64 * period;
            if start >= end {
                break;
            }
            let segment_width = dash.min(end - start).max(2.0);
            let clipped_left = start.max(0.0);
            let clipped_right = (start + segment_width).min(f64::from(pixmap.width()));
            if clipped_left < clipped_right {
                if let Some(rect) = tiny_skia::Rect::from_xywh(
                    clipped_left as f32,
                    top as f32,
                    (clipped_right - clipped_left) as f32,
                    (bottom - top) as f32,
                ) {
                    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                }
            }
        }
    } else if let Some(rect) = tiny_skia::Rect::from_xywh(x, y - t / 2.0, width, t) {
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

pub(super) fn render_rect(
    pixmap: &mut Pixmap,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    color: &Color,
) {
    // tiny-skia's fill_rect fast path requires a full interior pixel. Preserve
    // sub-2px TeX rules by routing them through the anti-aliased path filler.
    if width < 2.0 || height < 2.0 {
        let Some(rect) = tiny_skia::Rect::from_xywh(x, y, width, height) else {
            return;
        };
        let path = PathBuilder::from_rect(rect);
        let mut paint = paint_for_color(color);
        paint.anti_alias = true;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        return;
    }
    let rect = tiny_skia::Rect::from_xywh(x, y, width, height);
    if let Some(rect) = rect {
        let paint = paint_for_color(color);
        pixmap.fill_rect(rect, &paint, Transform::identity(), None);
    }
}

// Each filled subpath has its own even-odd winding domain. A stroke
// retains all subpaths and uses screen-space width, even in scripts.
pub(super) fn path(
    canvas: &mut Pixmap,
    (x, y): (f32, f32),
    commands: &[PathCommand],
    fill: bool,
    color: &Color,
    em: f32,
    stroke_width: f32,
) {
    use PathCommand::*;
    let paint = paint_for_color(color);
    let cx = |v: f64| x + v as f32 * em;
    let cy = |v: f64| y + v as f32 * em;
    let mut draw = |builder: PathBuilder| {
        if let Some(path) = builder.finish() {
            if fill {
                canvas.fill_path(
                    &path,
                    &paint,
                    FillRule::EvenOdd,
                    Transform::identity(),
                    None,
                );
            } else {
                let stroke = Stroke {
                    width: stroke_width,
                    ..Default::default()
                };
                canvas.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
            }
        }
    };
    let mut builder = PathBuilder::new();
    for (i, cmd) in commands.iter().enumerate() {
        match *cmd {
            MoveTo { x, y } => {
                if fill && i > 0 {
                    draw(std::mem::take(&mut builder));
                }
                builder.move_to(cx(x), cy(y))
            }
            LineTo { x, y } => builder.line_to(cx(x), cy(y)),
            CubicTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => builder.cubic_to(cx(x1), cy(y1), cx(x2), cy(y2), cx(x), cy(y)),
            QuadTo { x1, y1, x, y } => builder.quad_to(cx(x1), cy(y1), cx(x), cy(y)),
            Close => builder.close(),
        }
    }
    draw(builder)
}
