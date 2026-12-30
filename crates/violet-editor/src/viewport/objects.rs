//! Join source anchors to cached media. Only the logical boxes enter the
//! paragraph cache. Bitmaps and temporary fallback labels belong to this frame.
use super::*;
use std::sync::Arc;
use violet_document::{InlineMetrics, OBJECT_ANCHOR};

impl Viewport {
    /// Book images each own a row and one byte anchor in the chapter.
    pub fn book_images(&self) -> impl Iterator<Item = (usize, Bounds<Pixels>)> + '_ {
        self.visible.iter().filter_map(|row| {
            let image = row.images.first()?;
            matches!(
                row.content.objects().next(),
                Some((_, violet_document::Media::BookImage { .. }))
            )
            .then(|| (row.content.start, image.bounds(row)))
        })
    }
    pub fn diagram_at(&self, p: Point<Pixels>) -> Option<(usize, Bitmap)> {
        let row = self.at(p)?;
        if !row.content.text.is_empty() {
            return None;
        }
        let image = row.images.first()?;
        image
            .bounds(row)
            .contains(&p)
            .then(|| (row.n, image.bitmap.clone()))
    }
    pub fn bounds_at(&self, b: usize) -> Option<Bounds<Pixels>> {
        let row = self.visible.iter().find(|r| r.contains(b))?;
        Some(row.caret_bounds(b))
    }
}

pub(super) struct PlacedImage {
    pub bitmap: Bitmap,
    pub layout: ObjectBox,
    part: usize,
    paint_size: gpui::Size<Pixels>,
    paint_rise: Option<Pixels>,
}

impl PlacedImage {
    pub fn centered(part: usize, bitmap: Bitmap, scale: f32) -> Self {
        let paint_size = size(px(bitmap.w * scale), px(bitmap.h * scale));
        Self {
            part,
            layout: ObjectBox {
                index: 0,
                advance: paint_size.width,
                height: paint_size.height + px(6.),
                rise: None,
            },
            paint_size,
            paint_rise: None,
            bitmap,
        }
    }

    fn place(part: usize, bitmap: Bitmap, available: f32, limit: f32, density: f32) -> Self {
        let Some(formula) = bitmap.formula else {
            let scale = (available / bitmap.w).min(limit / bitmap.h).min(1.);
            return Self::centered(part, bitmap, scale);
        };
        let metrics = formula.metrics;
        let scale = (available / metrics.advance)
            .min(limit / metrics.height)
            .min(1.);
        // Keep exact logical advances. Snap the two paint dimensions to whole
        // device pixels so texture filtering is independent of the line's x.
        let frame = bitmap.image.size(0);
        let snap = |pixels: f32| px((pixels * scale).round() / density);
        let dimension = |pixels: i32| snap(pixels as f32).max(px(1. / density));
        Self {
            part,
            layout: ObjectBox {
                index: 0,
                advance: px(metrics.advance * scale),
                height: px(metrics.height * scale),
                rise: Some(px(metrics.baseline * scale)),
            },
            paint_size: size(dimension(frame.width.0), dimension(frame.height.0)),
            paint_rise: Some(snap(formula.raster_baseline * density)),
            bitmap,
        }
    }

    pub fn bounds(&self, row: &Visible) -> Bounds<Pixels> {
        let (i, x) = row.visual_coords(self.layout.index);
        self.bounds_at(row, i, x)
    }

    pub fn paint(&self, row: &Visible, i: usize, x: Pixels, w: &mut Window) {
        let bounds = self.bounds_at(row, i, x);
        if bounds.intersects(&w.content_mask().bounds) {
            let _ = w.paint_image(
                bounds,
                bounds,
                Default::default(),
                self.bitmap.image.clone(),
                0,
                false,
            );
        }
    }

    fn bounds_at(&self, row: &Visible, i: usize, x: Pixels) -> Bounds<Pixels> {
        let line = row.layout.line(i);
        let offset = match self.paint_rise {
            Some(rise) => line.baseline - rise,
            None => row.layout.text_center(line) - self.paint_size.height * 0.5,
        };
        Bounds::new(point(x, row.origin.y + line.top + offset), self.paint_size)
    }
}

/// A single source for font metrics and cache keys during column measurement
/// and actual typesetting. Only resolve a font when a formula needs one.
pub(super) struct Objects<'a> {
    page: &'a Page<'a>,
    style: TextStyle,
    header: bool,
    w: &'a Window,
    metrics: Option<InlineMetrics>,
}

impl<'a> Objects<'a> {
    pub fn new(page: &'a Page<'a>, style: TextStyle, header: bool, w: &'a Window) -> Self {
        Self {
            page,
            style,
            header,
            w,
            metrics: None,
        }
    }

    fn key(&mut self, media: &Media, block: bool) -> Asset {
        let page = self.page;
        if block || !matches!(media, Media::Formula(..)) {
            return Asset::new(media, page.path, page.theme.dark, page.fonts.body);
        }
        let style = self.style;
        let metrics = self.metrics.get_or_insert_with(|| {
            let system = self.w.text_system();
            let run = style.run(page, 1, Ink::Normal, self.header);
            let id = system.resolve_font(&run.font);
            let cap = system.cap_height(id, px(style.size));
            InlineMetrics::from_text(cap.into(), self.w.scale_factor())
        });
        Asset::new(media, page.path, page.theme.dark, style.size).with_inline_metrics(*metrics)
    }

    pub fn resolve(
        &mut self,
        p: &mut Arc<Projection>,
        mut fetch: impl FnMut(&Asset) -> Option<Bitmap>,
    ) -> (Vec<PlacedImage>, bool) {
        let mut images = Vec::with_capacity(p.objects().len());
        let standalone = !self.style.cell && p.objects().len() == 1 && p.text.trim().is_empty();
        let mut centered = false;
        let mut labels = Vec::new();
        for (part, media) in p.objects() {
            let block = standalone
                && matches!(
                    media,
                    Media::Formula(_, true) | Media::Image(_) | Media::BookImage { .. }
                );
            let key = self.key(media, block);
            if let Some(bitmap) = fetch(&key) {
                centered |= block;
                let limit = if block {
                    520.
                } else {
                    60_f32.max(self.style.size * 1.5)
                };
                images.push(PlacedImage::place(
                    part,
                    bitmap,
                    self.style.available,
                    limit,
                    self.w.scale_factor(),
                ));
            } else {
                let label: &str = match media {
                    Media::BookImage { .. } => "▧",
                    Media::Formula(s, _) | Media::Image(s) => s,
                    Media::Diagram(_) => continue,
                };
                labels.push((part, label.replace(['\n', '\r'], " ")));
            }
        }
        bind(p, &mut images, &labels);
        (images, centered)
    }

    // GPUI owns visual ordering when clusters are non-monotone. Only this
    // fallback needs to approximate the object's advance with native spaces.
    pub fn native_fallback(&self, p: &mut Arc<Projection>, images: &mut [PlacedImage]) {
        let run = self
            .style
            .run(self.page, OBJECT_ANCHOR.len(), Ink::Object, self.header);
        let line =
            self.w
                .text_system()
                .layout_line(OBJECT_ANCHOR, px(self.style.size), &[run], None);
        let unit = line.width.max(px(1.));
        let labels: Vec<_> = images
            .iter()
            .map(|image| {
                let count = (image.layout.advance / unit).ceil().max(1.) as usize;
                (image.part, OBJECT_ANCHOR.repeat(count))
            })
            .collect();
        bind(p, images, &labels);
    }
}

fn bind(p: &mut Arc<Projection>, images: &mut [PlacedImage], labels: &[(usize, String)]) {
    if !labels.is_empty() {
        Arc::make_mut(p).replace_objects(labels);
    }
    for image in images {
        image.layout.index = p.parts[image.part].visible.start;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formula(expr: &str, size: f32, density: f32) -> Bitmap {
        Asset::new(
            &Media::Formula(expr.into(), false),
            Path::new(""),
            true,
            size,
        )
        .with_inline_metrics(InlineMetrics::from_text(0., density))
        .decode()
        .unwrap()
    }

    #[test]
    fn inline_formula_anchors_follow_ink_and_scale() {
        for expr in ["x", "x_i", "x^2", "x_i^2", "x(t)", "x(t_i)^2"] {
            for (scale, density) in [(1., 1.), (0.6, 1.25), (0.75, 1.5), (1., 2.)] {
                let bitmap = formula(expr, 20., density);
                let frame = bitmap.image.size(0);
                let formula = bitmap.formula.unwrap();
                let metrics = formula.metrics;
                // Inspect just the base x, excluding the scripts to its right.
                let bottom = bitmap
                    .image
                    .as_bytes(0)
                    .unwrap()
                    .chunks_exact(4 * frame.width.0 as usize)
                    .rposition(|row| {
                        row.as_chunks::<4>()
                            .0
                            .iter()
                            .take((10. * density) as usize)
                            .any(|pixel| pixel[3] > 115)
                    })
                    .unwrap()
                    + 1;
                assert!(
                    (bottom as f32 - formula.raster_baseline * density).abs() <= 1.,
                    "{expr}"
                );
                let image = PlacedImage::place(0, bitmap, metrics.advance * scale, 60., density);
                assert!((image.layout.advance - px(metrics.advance * scale)).abs() < px(0.001));
                assert!(
                    (image.paint_size.width * density - px((frame.width.0 as f32 * scale).round()))
                        .abs()
                        < px(0.001)
                );
                assert!(
                    ((image.paint_rise.unwrap() - px(formula.raster_baseline * scale)) * density)
                        .abs()
                        <= px(0.501)
                );
            }
        }
    }

    #[test]
    fn missing_labels_relocate_following_objects_only_in_the_current_frame() {
        let text = Rope::from_str("甲$a$乙$P(x,y)$丙");
        let doc = Document::markdown(&text, || false);
        let source = Arc::new(doc.line(&text, 0, Mode::Reading, None, 0));
        let mut p = source.clone();
        let mut images = [PlacedImage::place(
            p.objects().nth(1).unwrap().0,
            formula("P(x,y)", 19., 1.),
            300.,
            60.,
            1.,
        )];
        bind(&mut p, &mut images, &[]);
        assert!(Arc::ptr_eq(&p, &source));
        let index = images[0].layout.index;
        assert_eq!(p.source(index), "甲$a$乙".len());
        bind(
            &mut p,
            &mut images,
            &[(source.objects().next().unwrap().0, "Pending".into())],
        );
        assert!(!Arc::ptr_eq(&p, &source));
        assert_eq!(images[0].layout.index, "甲Pending乙".len());
        assert_eq!(source.text, format!("甲{OBJECT_ANCHOR}乙{OBJECT_ANCHOR}丙"));
        assert_eq!(p.source(images[0].layout.index), source.source(index));
    }
}
