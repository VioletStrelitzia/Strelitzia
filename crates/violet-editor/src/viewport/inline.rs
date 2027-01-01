// hygiene: allow-long(reason="Inline layout, painting and hit testing share one geometry model and its regression tests.")
//! Mixed-size Markdown and continuation indents. GPUI shapes text once. The
//! adjusted advances drive wrapping and hit testing. Plain rows use GPUI directly.
use super::*;
mod stable;
use gpui::{Hsla, LineLayout, ShapedGlyphs, ShapedRun, TextRun, WrapBoundary, WrappedLineLayout};
use icu_segmenter::LineSegmenter;
use violet_core::grapheme_starts;

pub(super) enum Shaping {
    Native(WrappedLine),
    Inline(Box<Inline>),
}

impl std::ops::Deref for Shaping {
    type Target = WrappedLineLayout;
    fn deref(&self) -> &Self::Target {
        match self {
            Self::Native(line) => line,
            Self::Inline(line) => &line.layout,
        }
    }
}

impl Shaping {
    pub(super) fn indent(&self, line: usize) -> Pixels {
        match self {
            Self::Inline(row) if line > 0 => row.indent,
            _ => px(0.),
        }
    }

    pub(super) fn extra_bytes(&self) -> usize {
        match self {
            Self::Native(line) => line.text.len(),
            Self::Inline(row) => size_of::<Inline>() + row.spans.capacity() * size_of::<Span>(),
        }
    }
}

pub(super) struct Inline {
    layout: WrappedLineLayout,
    indent: Pixels,
    spans: Vec<Span>,
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Prose,
    Cell,
}

// The projection already expands tabs. Align a continuation with the text
// after a list marker, while leaving the real indentation editable on line one.
pub(super) fn content_start(text: &str) -> usize {
    let trimmed = text.trim_start_matches(' ');
    let mut body = trimmed;
    if let Some((token, rest)) = trimmed.split_once(' ') {
        let numbered = token
            .strip_suffix(['.', ')'])
            .is_some_and(|n| (1..=9).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()));
        if numbered || matches!(token, "-" | "+" | "*" | ">") {
            body = rest.trim_start_matches(' ');
            if let Some(("[ ]" | "[x]" | "[X]", rest)) = body.split_at_checked(3)
                && rest.starts_with(' ')
            {
                body = rest.trim_start_matches(' ');
            }
        }
    }
    if body.is_empty() {
        0
    } else {
        text.len() - body.len()
    }
}

struct Span {
    line: usize,
    run: usize,
    glyphs: Range<usize>,
    x: Pixels,
    width: Pixels,
    size: Pixels,
    ink: Ink,
    // Index in the frame's media list. Its line and x come from precisely
    // the same wrap pass as ordinary glyphs.
    object: Option<usize>,
    color: Hsla,
}

impl Inline {
    /// Source text changes only the continuation indent. GPUI has already
    /// shaped and positioned every glyph, including the font fallbacks.
    /// Keep its immutable layout and split just the colour runs at wraps.
    pub(super) fn indented(
        source: std::sync::Arc<LineLayout>,
        p: &Projection,
        runs: &[TextRun],
        width: Pixels,
        indent: Pixels,
        prior: Option<(&Projection, &RowLayout)>,
    ) -> Option<Self> {
        let mut previous = 0;
        let mut styles = p.parts.iter().zip(runs).peekable();
        let mut spans: Vec<Span> = Vec::with_capacity(source.runs.len());
        for (ri, run) in source.runs.iter().enumerate() {
            let mut end = 0;
            for (gi, glyph) in run.glyphs.iter().enumerate() {
                if glyph.index < previous {
                    // Native bidi shaping owns the visual order.
                    return None;
                }
                previous = glyph.index;
                if glyph.index >= end {
                    while styles
                        .next_if(|(part, _)| part.visible.end <= glyph.index)
                        .is_some()
                    {}
                    let (part, style) = *styles.peek()?;
                    end = part.visible.end;
                    let x = glyph.position.x;
                    if let Some(last) = spans.last_mut() {
                        last.width = x - last.x;
                    }
                    spans.push(Span {
                        line: 0,
                        run: ri,
                        glyphs: gi..gi,
                        x,
                        width: px(0.),
                        size: source.font_size,
                        ink: Ink::Normal,
                        object: None,
                        color: style.color,
                    });
                }
                spans.last_mut()?.glyphs.end = gi + 1;
            }
        }
        let last = spans.last_mut()?;
        last.width = source.width - last.x;
        let mut layout = WrappedLineLayout {
            unwrapped_layout: source,
            wrap_width: Some(width),
            ..Default::default()
        };
        wrap(&mut layout, p, width, indent, prior);
        let spans = split_spans(spans, &layout);
        Some(Self {
            layout,
            indent,
            spans,
        })
    }

    pub(super) fn new(
        source: &LineLayout,
        p: &Projection,
        runs: &[TextRun],
        wrap_width: Option<Pixels>,
        kind: Kind,
        objects: &[ObjectBox],
    ) -> Option<Self> {
        let em = source.font_size;
        let pad = em * 0.24;
        let code_size = (em
            * if matches!(kind, Kind::Cell) {
                0.9
            } else {
                0.82
            })
        .max(px(10.));
        let mut line = LineLayout {
            len: source.len,
            ascent: source.ascent,
            descent: source.descent,
            font_size: em,
            runs: Vec::with_capacity(source.runs.len()),
            ..Default::default()
        };
        let mut indent = px(0.);
        let mut styles = p.parts.iter().zip(runs).peekable();
        let mut previous = 0;
        let mut x = px(0.);
        let mut advance = px(0.);
        let mut scale = 1.;
        let mut active = None;
        let mut spans: Vec<Span> = Vec::with_capacity(p.parts.len());
        let mut widths = objects.iter().enumerate().peekable();
        let mut object_end = 0;
        for (ri, run) in source.runs.iter().enumerate() {
            let mut glyphs = ShapedGlyphs::with_capacity(run.glyphs.len());
            for original in &run.glyphs {
                // Preserve native shaping and visual order for bidirectional runs.
                if original.index < previous {
                    return None;
                }
                previous = original.index;
                if original.index < object_end {
                    continue;
                }
                let gi = glyphs.len();
                x += (original.position.x - advance) * scale;
                advance = original.position.x;
                while styles
                    .next_if(|(part, _)| part.visible.end <= original.index)
                    .is_some()
                {}
                let &(part, style) = styles.peek()?;
                let changed = active != Some(part.visible.start);
                if changed || gi == 0 {
                    if let Some(last) = spans.last_mut() {
                        last.width = x - last.x;
                        if changed && last.ink == Ink::Code {
                            x += pad;
                        }
                        if changed && last.ink == Ink::ListMarker {
                            x += em * 0.45;
                            indent = wrap_width.map_or(px(0.), |width| x.min(width * 0.4));
                        }
                    }
                    let ink = part.ink;
                    let size = match ink {
                        Ink::Code => code_size,
                        Ink::ListMarker if p.text[part.visible.clone()].starts_with('•') => {
                            em * 0.72
                        }
                        _ => em,
                    };
                    scale = size / em;
                    if changed && ink == Ink::Code {
                        x += pad;
                    }
                    active = Some(part.visible.start);
                    spans.push(Span {
                        line: 0,
                        run: ri,
                        glyphs: gi..gi,
                        x,
                        width: px(0.),
                        size,
                        ink,
                        object: None,
                        color: style.color,
                    });
                }
                let mut glyph = original.clone();
                glyph.position = point(x, glyph.position.y * scale);
                glyphs.push(glyph);
                spans.last_mut()?.glyphs.end = gi + 1;
                if let Some((index, object)) =
                    widths.next_if(|(_, object)| object.index == original.index)
                {
                    // One glyph, one hit target, one indivisible line-break unit.
                    // Replace the font advance, including at the end of a line.
                    object_end = part.visible.end;
                    spans.last_mut()?.object = Some(index);
                    x += object.advance;
                    scale = 0.;
                }
            }
            line.runs.push(ShapedRun {
                font_id: run.font_id,
                glyphs,
            });
        }
        if widths.next().is_some() {
            return None;
        }
        x += (source.width - advance) * scale;
        let last = spans.last_mut()?;
        last.width = x - last.x;
        line.width = if last.ink == Ink::Code { x + pad } else { x };
        let mut layout = WrappedLineLayout {
            unwrapped_layout: line.into(),
            wrap_width,
            ..Default::default()
        };
        if let Some(width) = wrap_width
            && layout.unwrapped_layout.width > width
        {
            // A wide formula may need the full continuation line in a narrow list.
            for object in objects {
                indent = indent.min((width - object.advance).max(px(0.)));
            }
            wrap(&mut layout, p, width, indent, None);
            spans = split_spans(spans, &layout);
        }
        Some(Self {
            layout,
            indent,
            spans,
        })
    }

    fn visible_spans(&self, lines: &Range<usize>) -> &[Span] {
        if self.layout.wrap_boundaries.is_empty() {
            return &self.spans;
        }
        let start = self.spans.partition_point(|span| span.line < lines.start);
        let end = self.spans.partition_point(|span| span.line < lines.end);
        &self.spans[start..end]
    }

    pub(super) fn background(
        &self,
        row: &Visible,
        lines: &Range<usize>,
        theme: Theme,
        w: &mut Window,
    ) {
        let pad = self.layout.font_size() * 0.24;
        for span in self.visible_spans(lines) {
            if span.ink != Ink::Code {
                continue;
            }
            let line = row.layout.line(span.line);
            let h = (span.size * 1.42).min(line.height - px(2.));
            let pos = row.origin
                + point(
                    row.align_offset(span.line) + span.x - pad,
                    line.top + row.layout.text_center(line) - h * 0.5,
                );
            w.paint_quad(
                fill(
                    Bounds::new(pos, size(span.width + pad * 2., h)),
                    rgb(theme.raised),
                )
                .corner_radii(px(4.)),
            );
        }
    }

    pub(super) fn paint_objects(&self, row: &Visible, lines: &Range<usize>, w: &mut Window) {
        for span in self.visible_spans(lines) {
            if let Some(index) = span.object {
                let x = row.origin.x + row.align_offset(span.line) + span.x;
                row.images[index].paint(row, span.line, x, w);
            }
        }
    }

    pub(super) fn paint(&self, row: &Visible, lines: &Range<usize>, w: &mut Window) {
        let layout = &self.layout.unwrapped_layout;
        let clip = w.content_mask().bounds;
        w.paint_layer(|w| {
            for span in self.visible_spans(lines) {
                if span.object.is_some() {
                    continue;
                }
                let line = row.layout.line(span.line);
                let top = row.origin.y + line.top;
                if top >= clip.bottom() || top + line.height <= clip.top() {
                    continue;
                }
                let center = row.layout.text_center(line);
                let baseline = center + (line.baseline - center) * (span.size / layout.font_size);
                let start = point(
                    row.origin.x + row.align_offset(span.line) + span.x,
                    top + baseline,
                );
                let run = &layout.runs[span.run];
                let origin = start - point(run.glyphs[span.glyphs.start].position.x, px(0.));
                for glyph in &run.glyphs[span.glyphs.clone()] {
                    let pos = origin + glyph.position;
                    if glyph.is_emoji {
                        let _ = w.paint_emoji(pos, run.font_id, glyph.id, span.size);
                    } else {
                        let _ = w.paint_glyph(pos, run.font_id, glyph.id, span.size, span.color);
                    }
                }
                let offset = match span.ink {
                    Ink::Link => span.size * 0.14,
                    Ink::Strike => span.size * -0.3,
                    _ => continue,
                };
                w.paint_quad(fill(
                    Bounds::new(start + point(px(0.), offset), size(span.width, px(1.))),
                    span.color,
                ));
            }
        });
    }
}

fn wrap(
    layout: &mut WrappedLineLayout,
    p: &Projection,
    width: Pixels,
    indent: Pixels,
    prior: Option<(&Projection, &RowLayout)>,
) {
    let resume = prior.and_then(|(old, row)| stable::resume(old, row, p, layout, width, indent));
    let suffix = prior
        .filter(|_| resume.is_none())
        .and_then(|(old, row)| stable::suffix(old, row, p, layout, indent));
    let (run_start, glyph_start, base, mut start) = resume.unwrap_or((0, 0, 0, px(0.)));
    let text = p.text.as_str();
    let mut parts = p.parts.iter().peekable();
    let line = &layout.unwrapped_layout;
    let segmenter = LineSegmenter::new_for_non_complex_scripts(Default::default());
    let mut breaks = segmenter
        .segment_str(&text[base..])
        .map(|i| base + i)
        .peekable();
    let mut clusters = grapheme_starts(&text[base..]).map(|i| base + i).peekable();
    let mut glyphs = line
        .runs
        .iter()
        .enumerate()
        .skip(run_start)
        .flat_map(|(run_ix, run)| {
            run.glyphs
                .iter()
                .enumerate()
                .skip(if run_ix == run_start { glyph_start } else { 0 })
                .map(move |(glyph_ix, glyph)| (WrapBoundary { run_ix, glyph_ix }, glyph))
        })
        .peekable();
    let mut limit = if resume.is_some() {
        width - indent
    } else {
        width
    };
    let mut candidate = None;
    let mut cluster = None;
    while let Some((at, glyph)) = glyphs.next() {
        let x = glyph.position.x;
        while clusters.next_if(|i| *i < glyph.index).is_some() {}
        if clusters.next_if_eq(&glyph.index).is_some() && x > start {
            cluster = Some((at, x));
            while breaks.next_if(|i| *i < glyph.index).is_some() {}
            if breaks.next_if_eq(&glyph.index).is_some() {
                while parts
                    .next_if(|part| part.visible.end <= glyph.index)
                    .is_some()
                {}
                // Prefer a break before a short code span or between path components.
                // Long tokens still have the grapheme fallback below.
                let in_token = parts.peek().is_some_and(|part| {
                    part.ink == Ink::Code
                        && glyph.index > part.visible.start
                        && (text.as_bytes()[glyph.index - 1] == b'-' || part.visible.len() <= 24)
                });
                if !in_token {
                    candidate = cluster;
                }
            }
        }
        let end = glyphs.peek().map_or(line.width, |(_, g)| g.position.x);
        // If the old word break would still leave this cluster off-screen on
        // the next line, break immediately before the cluster instead.
        if end > start + limit
            && let Some((boundary, next)) = candidate
                .take()
                .filter(|(_, next)| end - *next <= width - indent)
                .or(cluster.take())
        {
            layout.wrap_boundaries.push(boundary);
            if let Some((at, remaining)) = suffix
                && at == boundary
            {
                layout.wrap_boundaries.extend_from_slice(remaining);
                break;
            }
            start = next;
            limit = width - indent;
        }
    }
}

// Store line-local coordinates once so cursor and selection repaints need no reshaping.
fn split_spans(spans: Vec<Span>, layout: &WrappedLineLayout) -> Vec<Span> {
    let mut result = Vec::with_capacity(spans.len() + layout.wrap_boundaries.len());
    let mut wraps = layout.wrap_boundaries.iter().peekable();
    let mut line = 0;
    let mut start = px(0.);
    for mut span in spans {
        while let Some(b) = wraps.next_if(|b| b.run_ix == span.run && b.glyph_ix < span.glyphs.end)
        {
            let x = layout.runs()[b.run_ix].glyphs[b.glyph_ix].position.x;
            if b.glyph_ix > span.glyphs.start {
                let width = x - span.x;
                result.push(Span {
                    glyphs: span.glyphs.start..b.glyph_ix,
                    x: span.x - start,
                    width,
                    line,
                    ..span
                });
                span.glyphs.start = b.glyph_ix;
                span.width -= width;
                span.x = x;
            }
            line += 1;
            start = x;
        }
        span.line = line;
        span.x -= start;
        result.push(span);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{FontId, GlyphId, ShapedGlyph};

    // One nominal ten-pixel cluster per anchor, replaced by its measured box.
    pub(super) fn row(raw: &str, advances: &[f32], width: f32) -> (Projection, Inline) {
        let text = Rope::from_str(raw);
        let doc = Document::markdown(&text, || false);
        let p = doc.line(&text, 0, Mode::Reading, None, 0);
        assert_eq!(p.objects().len(), advances.len());
        let objects: Vec<_> = p
            .objects()
            .zip(advances)
            .map(|((part, _), &advance)| ObjectBox {
                index: p.parts[part].visible.start,
                advance: px(advance),
                height: px(20.),
                rise: Some(px(15.)),
            })
            .collect();
        let mut glyphs = ShapedGlyphs::default();
        for (i, (index, _)) in p.text.char_indices().enumerate() {
            glyphs.push(ShapedGlyph {
                id: GlyphId(0),
                index,
                position: pt(i as f32 * 10., 0.),
                is_emoji: false,
            });
        }
        let source = LineLayout {
            len: p.text.len(),
            width: px(glyphs.len() as f32 * 10.),
            font_size: px(20.),
            ascent: px(13.),
            descent: px(3.),
            runs: vec![ShapedRun {
                font_id: FontId(0),
                glyphs,
            }],
        };
        let runs = vec![TextRun::default(); p.parts.len()];
        let line = Inline::new(&source, &p, &runs, Some(px(width)), Kind::Prose, &objects).unwrap();
        (p, line)
    }

    #[test]
    fn inline_math_uses_bitmap_width_for_text_and_hit_testing() {
        let (p, line) = row("甲$a$$b$乙$c$", &[12.5, 22., 13.], 500.);
        let layout = &line.layout.unwrapped_layout;
        assert_eq!(layout.runs[0].glyphs.len(), 5);
        assert_eq!(layout.width, px(67.5));
        for (at, x) in [
            (0, 0.),
            (3, 10.),
            (6, 22.5),
            (9, 44.5),
            (12, 54.5),
            (15, 67.5),
        ] {
            assert_eq!(layout.x_for_index(p.visible(at)), px(x));
            assert_eq!(p.source(layout.closest_index_for_x(px(x))), at);
        }
        assert_eq!(p.source(layout.closest_index_for_x(px(12.))), 3);
        assert_eq!(p.source(layout.closest_index_for_x(px(21.))), 6);
    }

    #[test]
    fn revisiting_tabs_shares_only_matching_visual_rows() {
        use std::{rc::Rc, sync::Arc};
        let style = TextStyle {
            size: 20.,
            height: 24.,
            available: 320.,
            mono: false,
            wrap: true,
            cell: false,
        };
        let project = |raw: &str| {
            let (p, line) = row(raw, &[], 320.);
            (
                Arc::new(p),
                RowLayout::new(Shaping::Inline(Box::new(line)), px(24.), Box::default()),
            )
        };
        let mut a = Viewport::default();
        let (first, layout) = project("[同名](a.md)");
        let original = a
            .cache
            .layout(0, 0, &first, style, &[], |_| Some(layout))
            .unwrap();
        let mut b = Viewport::default();
        b.reuse_layouts(&mut a);
        assert_eq!(Arc::strong_count(&first), 1);
        let (different, layout) = project("另一篇");
        b.cache
            .layout(0, 0, &different, style, &[], |_| Some(layout))
            .unwrap();
        let mut c = Viewport::default();
        c.reuse_layouts(&mut b);
        let (current, _) = project("[同名](folder/longer.md)");
        let reused = c
            .cache
            .layout(0, 0, &current, style, &[], |_| {
                panic!("re-shaped the same visual runs")
            })
            .unwrap();
        assert!(Rc::ptr_eq(&original, &reused));
        assert_eq!(c.cache.shaped, 0);
        c.visible.push(Visible {
            n: 0,
            content: current.clone(),
            layout: reused,
            images: vec![],
            cell: None,
            origin: pt(0., 0.),
            bottom: px(24.),
        });
        assert_eq!(
            c.click_target(pt(10., 12.)).as_deref(),
            Some("folder/longer.md")
        );
        assert_eq!(c.hit(pt(19., 12.)), Some("[同名](folder/longer.md)".len()));
        let mut d = Viewport::default();
        d.reuse_layouts(&mut c);
        for (text, style) in [
            ("**同名**", style),
            (
                "[同名](b.md)",
                TextStyle {
                    available: 200.,
                    ..style
                },
            ),
            ("> [同名](b.md)", style),
        ] {
            let (p, layout) = project(text);
            let line = d
                .cache
                .layout(0, 0, &p, style, &[], |_| Some(layout))
                .unwrap();
            assert!(!Rc::ptr_eq(&original, &line));
        }
        assert_eq!(d.cache.shaped, 3);
        d.invalidate();
        assert!(
            d.cache
                .layout(0, 0, &current, style, &[], |_| None)
                .is_none()
        );
    }

    #[test]
    fn cached_object_positions_match_the_hit_map_after_wrapping() {
        let widths: Vec<_> = (0..120).map(|i| 10.5 + (i % 7) as f32 * 4.).collect();
        let raw = "点$P(x,y)$ ".repeat(widths.len());
        let (p, line) = row(&raw, &widths, 118.);
        let objects = p
            .objects()
            .zip(&widths)
            .map(|((part, _), &width)| ObjectBox {
                index: p.parts[part].visible.start,
                advance: px(width),
                height: px(16.),
                rise: Some(px(12.)),
            })
            .collect();
        let layout = RowLayout::new(Shaping::Inline(Box::new(line)), px(21.5), objects);
        let Shaping::Inline(line) = &layout.text else {
            unreachable!()
        };
        let anchors: Vec<_> = p.objects().map(|(part, _)| &p.parts[part]).collect();
        let mut seen = vec![];
        for i in 0..=layout.wrap_boundaries.len() {
            for span in line.visible_spans(&(i..i + 1)) {
                assert_eq!(span.line, i);
                let Some(index) = span.object else { continue };
                let part = anchors[index];
                assert_eq!(layout.coords(part.visible.start), (i, span.x));
                assert_eq!(p.source(layout.hit(i, span.x + px(1.))), part.source.start);
                assert_eq!(
                    p.source(layout.hit(i, span.x + px(widths[index] - 1.))),
                    part.source.end
                );
                seen.push(index);
            }
        }
        assert_eq!(seen, (0..widths.len()).collect::<Vec<_>>());
    }

    #[test]
    fn a_tall_object_changes_only_its_own_visual_line() {
        let (p, line) = row("甲乙丙$x$丁戊己", &[30.], 30.);
        let item = ObjectBox {
            index: p.parts[p.objects().next().unwrap().0].visible.start,
            advance: px(30.),
            height: px(42.),
            rise: Some(px(33.)),
        };
        let layout = RowLayout::new(Shaping::Inline(Box::new(line)), px(20.), Box::new([item]));
        assert_eq!(layout.wrap_boundaries.len(), 2);
        assert_eq!(layout.height(), px(82.));
        for (i, (top, base, height)) in [(0., 15., 20.), (20., 33., 42.), (62., 15., 20.)]
            .into_iter()
            .enumerate()
        {
            let frame = layout.line(i);
            assert_eq!(
                (frame.top, frame.baseline, frame.height),
                (px(top), px(base), px(height))
            );
            assert_eq!(layout.line_at(frame.top), i);
            assert_eq!(layout.line_at(frame.bottom() - px(0.1)), i);
            assert_eq!(layout.line_width(i), px(30.));
        }
        assert_eq!(layout.coords(item.index), (1, px(0.)));
        assert_eq!(p.source(layout.hit(1, px(1.))), "甲乙丙".len());
        assert_eq!(p.source(layout.hit(1, px(29.))), "甲乙丙$x$".len());

        let mut viewport = Viewport {
            bounds: rect(0., 0., 130., 140.),
            ..Default::default()
        };
        viewport.visible.push(Visible {
            n: 0,
            content: p.into(),
            layout: std::rc::Rc::new(layout),
            origin: pt(0., 2.),
            bottom: px(84.),
            cell: None,
            images: vec![],
        });
        let a = "甲乙丙".len();
        let b = "甲乙丙$x$".len();
        assert_eq!(viewport.vertical(0, true, false), Some(a));
        assert_eq!(viewport.vertical(a, true, false), Some(b));
        assert_eq!(viewport.vertical(b, false, false), Some(a));
        assert_eq!(viewport.vertical(a, false, false), Some(0));
        assert_eq!(viewport.bounds_at(a).unwrap(), rect(0., 22., 1.5, 42.));
        assert_eq!(viewport.hit(pt(25., 60.)), Some(b));
    }

    #[test]
    fn objects_share_ascent_and_depth_without_extra_leading() {
        let (p, line) = row("甲$x$$y$乙", &[15., 16.], 120.);
        let objects = p
            .objects()
            .zip([(15., 28., 23.), (16., 29., 12.)])
            .map(|((i, _), (advance, height, rise))| ObjectBox {
                index: p.parts[i].visible.start,
                advance: px(advance),
                height: px(height),
                rise: Some(px(rise)),
            })
            .collect();
        let layout = RowLayout::new(Shaping::Inline(Box::new(line)), px(20.), objects);
        assert_eq!(layout.line(0).baseline, px(23.));
        assert_eq!(layout.height(), px(23. + 17.));
        assert_eq!(layout.coords(p.visible("甲$x$".len())), (0, px(25.)));
    }

    #[test]
    fn both_halves_of_a_final_cluster_are_clickable() {
        for text in ["甲$x$", "$x$", "甲乙"] {
            let objects: &[f32] = if text.ends_with('$') { &[16.] } else { &[] };
            let (p, line) = row(text, objects, 100.);
            let layout = RowLayout::new(Shaping::Inline(Box::new(line)), px(20.), Box::default());
            let end = layout.line_width(0);
            let before = if text == "$x$" { 0 } else { "甲".len() };
            assert_eq!(p.source(layout.hit(0, end - px(9.))), before);
            assert_eq!(p.source(layout.hit(0, end - px(1.))), text.len());
        }
    }

    #[test]
    fn indented_lines_share_the_original_glyphs_and_preserve_wrap_positions() {
        let (p, line) = row("甲乙丙丁戊己庚辛壬癸", &[], 200.);
        let source = line.layout.unwrapped_layout;
        let runs = vec![TextRun::default(); p.parts.len()];
        let indented = Inline::indented(source.clone(), &p, &runs, px(40.), px(10.), None).unwrap();
        assert!(std::sync::Arc::ptr_eq(
            &source,
            &indented.layout.unwrapped_layout
        ));
        let layout = RowLayout::new(Shaping::Inline(Box::new(indented)), px(20.), Box::default());
        assert_eq!(layout.wrap_boundaries.len(), 2);
        for (line, index) in [0, 4, 7].into_iter().enumerate() {
            assert_eq!(layout.coords(3 * index), (line, px(0.)));
            assert_eq!(layout.hit(line, px(0.)), 3 * index);
            assert_eq!(
                layout.indent(line),
                if line == 0 { px(0.) } else { px(10.) }
            );
        }
        let mut backwards = source.runs[0].glyphs.clone().into_vec();
        backwards.reverse();
        let reordered = LineLayout {
            runs: vec![ShapedRun {
                font_id: FontId(0),
                glyphs: ShapedGlyphs::from_vec(backwards),
            }],
            ..Default::default()
        };
        assert!(Inline::indented(reordered.into(), &p, &runs, px(40.), px(10.), None).is_none());
    }

    #[test]
    fn fractional_lines_round_trip_at_every_wrap() {
        let (p, line) = row(&"甲乙丙丁".repeat(400), &[], 30.);
        let layout = RowLayout::new(Shaping::Inline(Box::new(line)), px(31.958), Box::default());
        assert!(layout.wrap_boundaries.len() > 500);
        for i in 0..=layout.wrap_boundaries.len() {
            let y = layout.line(i).top;
            assert_eq!(layout.line_at(y), i);
            assert_eq!(layout.line_at(y - px(0.05)), i.saturating_sub(1));
            let from = layout.hit(i, px(0.));
            assert_eq!(layout.coords(from), (i, px(0.)));
            assert_eq!(p.source(from), from);
        }
    }

    #[test]
    fn a_wide_formula_wraps_as_a_unit_even_in_a_list() {
        for raw in ["前文$x$后", "- 前文$x$后"] {
            let (p, line) = row(raw, &[48.], 50.);
            let mut edges = vec![px(0.)];
            for b in &line.layout.wrap_boundaries {
                let g = &line.layout.runs()[b.run_ix].glyphs[b.glyph_ix];
                assert!(p.parts.iter().all(|part| part.ink != Ink::Object
                    || g.index <= part.visible.start
                    || g.index >= part.visible.end));
                edges.push(g.position.x);
            }
            edges.push(line.layout.unwrapped_layout.width);
            assert!(edges.windows(2).any(|e| e[1] - e[0] == px(48.)));
            for (i, e) in edges.windows(2).enumerate() {
                let indent = if i == 0 { px(0.) } else { line.indent };
                assert!(e[1] - e[0] + indent <= px(50.));
            }
        }
    }
}
