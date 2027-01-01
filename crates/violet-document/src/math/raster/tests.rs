//! Compatibility fixtures and bounds adapted from ratex-render 0.1.16
//! resource_safety and transparent_background (MIT, Copyright (c) erweixin).
use super::super::{FormulaStyle, InlineMetrics};
use super::*;
use std::io::Cursor;

fn paint(list: &DisplayList, options: &Options, limit: u64) -> Result<(u32, u32, Vec<u8>), String> {
    super::paint(list, options, limit, (list.height, list.depth))
}
fn decode(png: &[u8]) -> (u32, u32, Vec<u8>) {
    let mut reader = png::Decoder::new(Cursor::new(png)).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    let size = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(size.color_type, png::ColorType::Rgba);
    (size.width, size.height, pixels)
}
fn oracle(list: &DisplayList, options: &Options) -> (u32, u32, Vec<u8>) {
    let opts = ratex_render::RenderOptions {
        font_size: options.font_size,
        padding: options.padding,
        background_color: Color::new(0., 0., 0., 0.),
        device_pixel_ratio: options.device_pixel_ratio,
        ..Default::default()
    };
    decode(&ratex_render::render_to_png(list, &opts).unwrap())
}
fn compare(label: &str, list: &DisplayList, options: &Options) {
    let expected = oracle(list, options);
    for (pass, got) in [
        paint(list, options, MAX_PIXELS).unwrap(),
        paint(list, options, MAX_PIXELS).unwrap(),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!((got.0, got.1), (expected.0, expected.1));
        assert_eq!(got.2.len(), expected.2.len());
        if let Some(i) = got.2.iter().zip(&expected.2).position(|(a, b)| a != b) {
            let changed = got
                .2
                .iter()
                .zip(&expected.2)
                .filter(|(x, y)| x != y)
                .count();
            panic!(
                "{label} pass {pass}, {} differing bytes, first at {i}, {} vs {}",
                changed, got.2[i], expected.2[i]
            );
        }
    }
}

#[test]
fn transparent_formula_pixels_match_the_locked_renderer_at_four_densities() {
    for expr in [
        "P（x，y）",
        r"\sigma",
        r"\frac{x_i}{y^2}",
        r"\sqrt{x^2+y^2}",
        r"\left(\sum_{i=1}^n a_i\right)^2",
        r"\int_{0}^{\pi}\sin x\,dx",
        r"\overline{xy}\rightarrow \hat z",
        r"\vec{a}+\vec{b}",
        r"\text{中文（坐标）}P(x,y)",
        r"\text{emoji 😀}",
        r"\begin{pmatrix}1&2\\3&4\end{pmatrix}",
        r"\boxed{x^{y_z}}",
        r"\color{red}{x}\,{\color{blue}{y}}",
        r"\textcolor{#80a0c080}{x=y}",
        r"\left|\frac{a+\frac b c}{x}\right|",
        r"\underbrace{1+2+3}_{6}",
    ] {
        for dark in [true, false] {
            for density in [1., 1.25, 1.5, 2.] {
                let metrics = InlineMetrics::from_text(13.68, density);
                let style = FormulaStyle {
                    display: false,
                    font_size: 19.,
                    dark,
                    inline: Some(metrics),
                };
                let (mut list, opts) = style.layout(expr).unwrap_or_else(|e| panic!("{expr}: {e}"));
                metrics.fit_canvas(&mut list, opts.font_size);
                let got = style.rasterize(expr, MAX_PIXELS).unwrap();
                let (w, h, rgba) = oracle(&list, &opts);
                assert_eq!((w, h), (got.width, got.height));
                assert!(got.rgba == rgba, "offset projection: {expr} at {density}");
                compare(
                    &format!("{expr} dark={dark} density={density}"),
                    &list,
                    &opts,
                );
            }
        }
    }
}

#[test]
fn display_export_and_editor_share_geometry_and_coverage() {
    for expr in [
        r"\alpha\neq\beta",
        r"\int_a^b f(x)\,dx",
        r"\sqrt{\frac{2}{3}}",
        r"\sum_{i=1}^n x_i",
    ] {
        let style = FormulaStyle {
            display: true,
            font_size: 19.,
            dark: false,
            inline: None,
        };
        let a = style.rasterize(expr, MAX_PIXELS).unwrap();
        let b = style.render(expr).unwrap();
        let (list, opts) = style.layout(expr).unwrap();
        assert_eq!(a.metrics, b.metrics);
        assert_eq!(a.raster_baseline, b.raster_baseline);
        assert_eq!((a.width, a.height, a.rgba), decode(&b.png));
        compare(expr, &list, &opts);
    }
}

#[test]
fn large_canvas_and_offscreen_dashes_are_bounded_before_allocation() {
    let style = FormulaStyle {
        display: true,
        font_size: 40.,
        dark: false,
        inline: None,
    };
    assert!(style.rasterize(r"\rule{1000em}{1000em}", u64::MAX).is_err());
    assert!(style.rasterize("x", 1).is_err());
    let opts = Options {
        font_size: 1.,
        padding: 0.,
        device_pixel_ratio: 1.,
    };
    let dashed = |x, width, thickness| DisplayList {
        width: 64.,
        height: 8.,
        depth: 0.,
        items: vec![DisplayItem::Line {
            x,
            y: 4.,
            width,
            thickness,
            color: Color::BLACK,
            dashed: true,
        }],
    };
    for (t, x) in [(1., 0.), (1.5, -4.)] {
        let a = paint(&dashed(x, 64. - x, t), &opts, 512).unwrap();
        let b = paint(&dashed(-1e9, 2e9, t), &opts, 512).unwrap();
        assert_eq!(a, b);
    }
    for w in [-1., f64::NAN, f64::INFINITY, f64::MAX] {
        let mut list = dashed(0., 8., 1.);
        list.width = w;
        assert!(paint(&list, &opts, u64::MAX).is_err());
    }
}

#[test]
fn same_glyph_on_a_smaller_canvas_rechecks_clipping_and_blending() {
    use ratex_types::path_command::PathCommand;
    let opts = Options {
        font_size: 24.,
        padding: 0.,
        device_pixel_ratio: 1.,
    };
    let c = Color::new(0.15, 0.5, 0.83, 0.44);
    let mut list = DisplayList {
        width: 3.,
        height: 2.,
        depth: 0.,
        items: vec![
            DisplayItem::Line {
                x: 0.,
                y: 0.8,
                width: 3.,
                thickness: 0.5,
                color: c,
                dashed: false,
            },
            DisplayItem::Rect {
                x: 0.5,
                y: 0.,
                width: 1.,
                height: 1.5,
                color: c,
            },
            DisplayItem::Path {
                x: 0.,
                y: 0.,
                commands: vec![
                    PathCommand::MoveTo { x: 0., y: 0. },
                    PathCommand::LineTo { x: 2., y: 2. },
                ],
                fill: false,
                color: c,
            },
            DisplayItem::GlyphPath {
                x: 0.75,
                y: 1.,
                scale: 1.,
                font: "Main-Regular".into(),
                char_code: 'X' as u32,
                color: c,
            },
        ],
    };
    for alpha in [1., 0.45, 1., 0., 0.75] {
        if let DisplayItem::GlyphPath { color, .. } = &mut list.items[3] {
            *color = Color::new(alpha, 0.3, 0.8, alpha);
        }
        for w in [3., 1., 3.] {
            list.width = w;
            compare("overlap and crop", &list, &opts);
        }
    }
}
