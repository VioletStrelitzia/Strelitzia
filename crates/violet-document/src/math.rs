//! RaTeX owns all coordinates inside the formula. The host supplies a type
//! size and a display scale, and positions the complete run on the text baseline.
mod plans;
mod raster;
pub use plans::FormulaLayouts;
use ratex_layout::LayoutOptions;
use ratex_types::{
    color::Color,
    display_item::{DisplayItem, DisplayList},
    math_style::MathStyle,
};

const PADDING: f32 = 2.;
const RASTER_SCALE: f32 = 2.;

/// Owned straight RGBA. The editor takes this storage without an image codec.
pub struct RasterFormula {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub metrics: FormulaMetrics,
    pub raster_baseline: f32,
    pub pixel_ratio: f32,
    pub supersampled: bool,
}
pub struct RenderedFormula {
    pub png: Vec<u8>,
    pub metrics: FormulaMetrics,
    /// Offset from the actual, pixel-aligned texture edge to the text baseline.
    pub raster_baseline: f32,
    /// Number of samples per logical pixel in the encoded image.
    pub pixel_ratio: f32,
    /// Resolve a 2x2 sample grid before uploading an inline image.
    pub supersampled: bool,
}

/// Logical typesetting dimensions. The pixel buffer may contain an additional
/// column or row of transparent padding due to the rasterizer rounding up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormulaMetrics {
    /// Padded advance on the document grid, independent of the target display.
    pub advance: f32,
    /// Logical distance from the padded top edge to the common baseline.
    pub baseline: f32,
    pub height: f32,
}

#[derive(Clone, Copy)]
pub struct FormulaStyle {
    pub display: bool,
    /// Requested text size, also the fallback for fonts without a cap height.
    pub font_size: f32,
    pub dark: bool,
    pub inline: Option<InlineMetrics>,
}

/// Immutable, hashable inputs shared by the layout worker and the bitmap cache.
/// Preserve the window's exact scale, including fractional display scales.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct InlineMetrics {
    cap_bits: u32,
    density_bits: u32,
}

impl InlineMetrics {
    pub fn from_text(cap_height: f32, density: f32) -> Self {
        Self {
            cap_bits: cap_height.to_bits(),
            density_bits: density.to_bits(),
        }
    }

    // Match the capitals once for an entire run. The surrounding font does
    // not determine the internal math axis, script positions or delimiters.
    fn em(self, fallback: f32) -> f32 {
        let cap = f32::from_bits(self.cap_bits);
        if cap.is_finite()
            && cap > 0.
            && let Some(h) =
                ratex_font::get_char_metrics(ratex_font::FontId::MathItalic, 'H' as u32)
            && h.height > 0.
        {
            let em = cap / h.height as f32;
            if em.is_normal() {
                return em;
            }
        }
        fallback
    }

    fn density(self) -> f32 {
        f32::from_bits(self.density_bits)
    }

    // Choose an integral number of samples per physical pixel, close to
    // our usual 2x raster. Width-constrained images can still be scaled down.
    fn supersampled(self) -> bool {
        (RASTER_SCALE / self.density()).round() >= 2.
    }

    fn raster_scale(self) -> f32 {
        self.density() * if self.supersampled() { 2. } else { 1. }
    }

    // Work from the final visual bounds, after TeX has included overhangs.
    // Snap the padded ascent and descent independently. All primitives keep
    // their original coordinates relative to the common baseline.
    fn edges(self, list: &DisplayList, size: f32) -> (f64, f64) {
        let em = f64::from(size) * f64::from(self.density());
        let pad = f64::from(PADDING) * f64::from(self.density());
        let edge = |value: f64| ((value * em + pad).ceil() - pad) / em;
        (edge(list.height), edge(list.depth))
    }
    #[cfg(test)]
    fn fit_canvas(self, list: &mut DisplayList, size: f32) {
        let (ascent, depth) = self.edges(list, size);
        let delta = ascent - list.height;
        list.height = ascent;
        list.depth = depth;
        if delta != 0. {
            for item in &mut list.items {
                match item {
                    DisplayItem::GlyphPath { y, .. }
                    | DisplayItem::Line { y, .. }
                    | DisplayItem::Rect { y, .. }
                    | DisplayItem::Path { y, .. } => *y += delta,
                }
            }
        }
    }
}

pub fn formula(input: &str, display: bool, font_size: f32, dark: bool) -> Result<Vec<u8>, String> {
    render_formula(input, display, font_size, dark).map(|rendered| rendered.png)
}

pub fn render_formula(
    input: &str,
    display: bool,
    font_size: f32,
    dark: bool,
) -> Result<RenderedFormula, String> {
    FormulaStyle {
        display,
        font_size,
        dark,
        inline: None,
    }
    .render(input)
}

// Full-width punctuation otherwise becomes a CJK text glyph even in math.
// Let the TeX parser choose the mode, including nested text and math. The
// text branch emits the literal code point without expanding it recursively.
fn parse_math(input: &str) -> ratex_parser::ParseResult<Vec<ratex_parser::ParseNode>> {
    if !input.contains(['（', '）', '，', '［', '］']) {
        return ratex_parser::parse(input);
    }
    let input = input.trim();
    let body = ["$$", "$"]
        .into_iter()
        .find_map(|delim| input.strip_prefix(delim)?.strip_suffix(delim))
        .unwrap_or(input);
    let mut parser = ratex_parser::Parser::new(body.trim());
    for (wide, narrow) in [
        ('（', '('),
        ('）', ')'),
        ('，', ','),
        ('［', '['),
        ('］', ']'),
    ] {
        if input.contains(wide) {
            let code = wide as u32;
            parser.gullet.set_text_macro(
                &wide.to_string(),
                &format!(r"\TextOrMath{{\char{code}}}{{{narrow}}}"),
            );
        }
    }
    parser.parse()
}

impl FormulaStyle {
    fn options(self, input: &str) -> Result<raster::Options, String> {
        if input.len() > 8192 || input.is_empty() {
            return Err("Invalid formula length".into());
        }
        if !self.font_size.is_finite() || self.font_size <= 0. {
            return Err("Invalid formula font size".into());
        }
        let mut render = raster::Options {
            font_size: self.font_size,
            padding: PADDING,
            device_pixel_ratio: RASTER_SCALE,
        };
        if let Some(metrics) = self.inline {
            // RaTeX clamps out-of-range ratios. Reject them before the two
            // coordinate systems can disagree about the sampling grid.
            if !(0.01..=16.).contains(&metrics.density()) {
                return Err("Invalid display scale".into());
            }
            render.font_size = metrics.em(self.font_size);
            render.device_pixel_ratio = metrics.raster_scale();
        }
        Ok(render)
    }

    fn plan(self, input: &str) -> Result<DisplayList, String> {
        let nodes = parse_math(input).map_err(|e| e.to_string())?;
        let options = LayoutOptions {
            style: if self.display {
                MathStyle::Display
            } else {
                MathStyle::Text
            },
            color: if self.dark {
                Color::rgb(0.98, 0.976, 0.96)
            } else {
                Color::rgb(0.08, 0.08, 0.075)
            },
            ..Default::default()
        };
        let root = ratex_layout::layout(&nodes, &options);
        ratex_layout::validate_layout(&root)?;
        Ok(ratex_layout::to_display_list(&root))
    }

    fn layout(self, input: &str) -> Result<(DisplayList, raster::Options), String> {
        let options = self.options(input)?;
        Ok((self.plan(input)?, options))
    }

    /// Explicit exports still produce PNG. Keep encoding off the display path.
    pub fn render(self, input: &str) -> Result<RenderedFormula, String> {
        let image = self.rasterize(input, raster::MAX_PIXELS)?;
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, image.width, image.height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_compression(png::Compression::Fast);
            encoder.set_filter(png::Filter::Sub);
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer
                .write_image_data(&image.rgba)
                .map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        Ok(RenderedFormula {
            png,
            metrics: image.metrics,
            raster_baseline: image.raster_baseline,
            pixel_ratio: image.pixel_ratio,
            supersampled: image.supersampled,
        })
    }

    pub fn rasterize(self, input: &str, limit: u64) -> Result<RasterFormula, String> {
        let (list, render) = self.layout(input)?;
        self.draw(&list, &render, limit)
    }

    fn draw(
        self,
        list: &DisplayList,
        render: &raster::Options,
        limit: u64,
    ) -> Result<RasterFormula, String> {
        let em = f64::from(render.font_size);
        let pad = f64::from(render.padding);
        // Record the complete logical box before any device grid rounding.
        // This includes the same fixed padding on all displays.
        let baseline = (list.height * em + pad) as f32;
        let height = (list.total_height() * em + 2. * pad) as f32;
        let edges = self.inline.map_or((list.height, list.depth), |i| {
            i.edges(list, render.font_size)
        });
        let (width, pixel_height, rgba) = raster::paint(list, render, limit, edges)?;
        Ok(RasterFormula {
            width,
            height: pixel_height,
            rgba,
            raster_baseline: ((edges.0 * em + pad) as f32)
                .clamp(-render.font_size, height + render.font_size),
            metrics: FormulaMetrics {
                // Keep the half-pixel document grid independent of image density.
                advance: ((list.width as f32 * render.font_size + 2. * render.padding)
                    * RASTER_SCALE)
                    .ceil()
                    / RASTER_SCALE,
                // Raised operators may have negative depth. Bound excessive
                // shifts without changing the normal baseline.
                baseline: baseline.clamp(-render.font_size, height + render.font_size),
                height,
            },
            pixel_ratio: render.device_pixel_ratio,
            supersampled: self.inline.is_some_and(InlineMetrics::supersampled),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(inline: Option<InlineMetrics>) -> FormulaStyle {
        FormulaStyle {
            font_size: 19.,
            dark: true,
            display: false,
            inline,
        }
    }

    #[test]
    fn coordinates_follow_computer_modern_metrics() {
        // Independent text-style reference from pdfLaTeX, 10 pt, in em.
        // See tools/math-reference.tex. RaTeX stores five decimal places.
        for (expr, width, height, depth) in [
            ("P", 0.780904, 0.683331, 0.),
            ("x", 0.571527, 0.430554, 0.),
            ("y", 0.526160, 0.430554, 0.194444),
            (",", 0.277779, 0.105554, 0.194444),
            ("(", 0.388890, 0.75, 0.25),
            (")", 0.388890, 0.75, 0.25),
            ("P(x,y)", 3.100812, 0.75, 0.25),
        ] {
            let (list, _) = style(None).layout(expr).unwrap();
            assert!((list.width - width).abs() < 1e-5, "{expr}");
            assert!((list.height - height).abs() < 1e-5, "{expr}");
            assert!((list.depth - depth).abs() < 1e-5, "{expr}");
        }
        let format = style(Some(InlineMetrics::from_text(13.68, 1.)));
        let (list, render) = format.layout("P(x,y)").unwrap();
        assert!((render.font_size * 0.683331 - 13.68).abs() < 0.001);
        assert_eq!(list.items.len(), 6);
        for (item, glyph) in list.items.iter().zip("P(x,y)".chars()) {
            let DisplayItem::GlyphPath { y, char_code, .. } = item else {
                panic!("missing glyph {glyph}");
            };
            assert_eq!(*char_code, glyph as u32);
            assert!((*y - list.height).abs() < 1e-8, "{glyph}");
        }
    }

    #[test]
    fn full_width_punctuation_uses_the_current_tex_mode() {
        for (typed, expected) in [
            ("P（x，y）", "P(x,y)"),
            (" $P（x，y）$ ", "P(x,y)"),
            ("$$P（x，y）$$", "P(x,y)"),
            ("P（x,y）+［0，1）", "P(x,y)+[0,1)"),
            (r"f\left（\frac{x}{y}\right）", r"f\left(\frac{x}{y}\right)"),
            (r"P_{（i，j）}（x，y）", "P_{(i,j)}(x,y)"),
            (
                r"\text{点（甲，乙）}P（x，y）",
                r"\text{点（甲，乙）}P(x,y)",
            ),
            (r"\verb|（，）| + P（x，y）", r"\verb|（，）| + P(x,y)"),
        ] {
            let actual = style(None).layout(typed).unwrap().0;
            let nodes = ratex_parser::parse(expected).unwrap();
            let reference = ratex_layout::layout(
                &nodes,
                &LayoutOptions {
                    style: MathStyle::Text,
                    color: Color::rgb(0.98, 0.976, 0.96),
                    ..Default::default()
                },
            );
            let reference = ratex_layout::to_display_list(&reference);
            assert_eq!(actual.items, reference.items, "{typed}");
            assert_eq!(actual.width, reference.width, "{typed}");
        }
    }

    #[test]
    fn canvas_padding_preserves_every_relative_position() {
        for expr in [
            "P(x,y)",
            "(x,y)",
            "P（x，y）",
            "f(x)+g(y)=Q(u,v)",
            "F(P(x,y))",
            "[a,b)",
            "(a,b)^2",
            "P_i(x_i,y^2)",
            r"P_{(i,j)}(x)",
            r"\mathbf{P(x,y)}",
            r"\textcolor{red}{f(x)}",
            r"P\left(x,y\right)",
            r"f\left(x_i\right)^2",
            r"P\Bigl(x,y\Bigr)",
            r"\big(x,y\big)",
            r"\langle u,v\rangle",
            r"\{(x,y)\}",
            r"P\left(\sqrt{x^2+y^2}\right)",
            r"P\left(\frac{x}{y},z\right)",
            r"P\left[\begin{matrix}x&y\\u&v\end{matrix}\right]",
            r"\left(\frac{x}{y}\right)+P(x,y)",
            r"x_{(i,j)} + x^{(a)}",
            r"\sqrt{f(x)}",
            r"\frac{P(x,y)}{n!}",
            r"\sigma + G_x + G_y",
            "n! + ?",
            "n! + P(x,y)",
            r"\colorbox{red}{abc}",
            r"\sum_{i=0}^n f(x_i)",
            r"\underline{P(x,y)}",
        ] {
            for display in [false, true] {
                let native_style = FormulaStyle {
                    display,
                    ..style(None)
                };
                let (native, _) = native_style.layout(expr).unwrap();
                for (cap, density) in [(0., 1.), (10., 1.25), (13.68, 1.5), (16., 1.75), (23., 2.)]
                {
                    let metrics = InlineMetrics::from_text(cap, density);
                    let (mut list, render) = FormulaStyle {
                        inline: Some(metrics),
                        ..native_style
                    }
                    .layout(expr)
                    .unwrap();
                    assert_eq!(list.items, native.items, "{expr}");
                    metrics.fit_canvas(&mut list, render.font_size);
                    assert_eq!(list.width, native.width, "{expr}");
                    assert_eq!(list.items.len(), native.items.len(), "{expr}");
                    for edge in [list.height, list.depth] {
                        let y = (edge * f64::from(render.font_size) + f64::from(PADDING))
                            * f64::from(density);
                        assert!((y - y.round()).abs() < 1e-8, "{expr} {y}");
                    }
                    for (mut expected, actual) in native.items.iter().cloned().zip(&list.items) {
                        match &mut expected {
                            DisplayItem::GlyphPath { y, .. }
                            | DisplayItem::Line { y, .. }
                            | DisplayItem::Rect { y, .. }
                            | DisplayItem::Path { y, .. } => *y += list.height - native.height,
                        }
                        assert_eq!(expected, *actual, "{expr}");
                    }
                }
            }
        }
    }

    #[test]
    fn display_scale_changes_only_the_raster() {
        for expr in [
            "P",
            "P(x,y)",
            "P（x，y）",
            r"P_i(x_i,y_i)",
            r"\frac{1}{x}",
            r"\sqrt{y}",
        ] {
            let render = |scale| {
                style(Some(InlineMetrics::from_text(13.68, scale)))
                    .render(expr)
                    .unwrap()
            };
            let reference = render(1.).metrics;
            for scale in [1., 1.125, 1.25, 1.5, 1.75, 2., 2.5, 3.] {
                let surface = render(scale);
                assert_eq!(surface.metrics, reference, "{expr} at {scale}");
                let y = surface.raster_baseline * scale;
                assert!((y - y.round()).abs() < 1e-4, "{expr} at {scale}");
                let gap = (surface.raster_baseline - reference.baseline) * scale;
                assert!((-1e-4..1.0001).contains(&gap));
            }
        }
    }

    #[test]
    fn unavailable_cap_height_falls_back_to_text_size() {
        for cap in [0., -1., f32::NAN, f32::INFINITY, f32::MAX] {
            let format = style(Some(InlineMetrics::from_text(cap, 1.)));
            assert_eq!(format.layout("P").unwrap().1.font_size, format.font_size);
        }
        for density in [0., -1., f32::NAN, f32::INFINITY, 17.] {
            assert!(
                style(Some(InlineMetrics::from_text(13.68, density)))
                    .render("P")
                    .is_err()
            );
        }
    }
}
