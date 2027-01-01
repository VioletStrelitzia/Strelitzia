use super::*;
use inline::Shaping;
use objects::Objects;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct TextStyle {
    pub size: f32,
    pub height: f32,
    pub available: f32,
    pub mono: bool,
    pub wrap: bool,
    pub cell: bool,
}

impl TextStyle {
    pub(super) fn run(self, page: &Page<'_>, len: usize, ink: Ink, bold: bool) -> gpui::TextRun {
        if self.cell {
            page.fonts.table_run(len, ink, bold, page.theme)
        } else {
            page.fonts.run(len, ink, self.mono, bold, page.theme)
        }
    }

    pub(super) fn layout(
        self,
        page: &Page<'_>,
        p: &Projection,
        images: &[PlacedImage],
        native: bool,
        previous: Option<(&Projection, &RowLayout)>,
        w: &Window,
    ) -> Option<RowLayout> {
        let blank = p.text.is_empty();
        let bold = p.row.header || p.row.heading > 0;
        let runs = if blank {
            vec![self.run(page, 1, Ink::Normal, bold)]
        } else {
            p.parts
                .iter()
                .map(|part| {
                    let mut run = self.run(page, part.visible.len(), part.ink, bold);
                    if part.ink == Ink::Code {
                        run.color =
                            rgb(page.theme.inline_color(&p.text[part.visible.clone()])).into();
                    } else if p.row.quote && part.ink == Ink::Normal {
                        run.color = rgb(page.theme.muted).into();
                    }
                    run
                })
                .collect()
        };
        let text: gpui::SharedString = if blank {
            " ".into()
        } else {
            p.text.clone().into()
        };
        let wrap = self.wrap.then(|| px(self.available.max(1.)));
        let size = px(self.size);
        let objects: Box<[_]> = images.iter().map(|image| image.layout).collect();
        let mixed = !images.is_empty()
            || (self.wrap
                && p.parts
                    .iter()
                    .any(|part| matches!(part.ink, Ink::Code | Ink::ListMarker)));
        if !native && mixed {
            let source = w.text_system().layout_line(text.clone(), size, &runs, None);
            let kind = if self.cell {
                inline::Kind::Cell
            } else {
                inline::Kind::Prose
            };
            if let Some(line) = inline::Inline::new(&source, p, &runs, wrap, kind, &objects) {
                return Some(RowLayout::new(
                    Shaping::Inline(Box::new(line)),
                    px(self.height),
                    objects,
                ));
            }
            if !objects.is_empty() {
                return None;
            }
        }
        // A continuation indent changes the available width. Shape first
        // without native wrapping so long source lines are broken only once.
        let indent = self.mono && wrap.is_some() && !native && !mixed;
        let at = if indent {
            inline::content_start(&p.text)
        } else {
            0
        };
        let shape = |width| {
            w.text_system()
                .shape_text(text.clone(), size, &runs, width, None)
                .ok()?
                .into_iter()
                .next()
        };
        let long = wrap.is_some() && p.text.len() >= 1024 && !mixed && !self.cell && !native;
        let mut line = shape(if at == 0 && !long { wrap } else { None })?;
        if (at > 0 || long)
            && let Some(width) = wrap
            && line.unwrapped_layout.width > width
        {
            let source = &line.unwrapped_layout;
            let indent = source.x_for_index(at).min(width * 0.4);
            if let Some(indented) =
                inline::Inline::indented(source.clone(), p, &runs, width, indent, previous)
            {
                return Some(RowLayout::new(
                    Shaping::Inline(Box::new(indented)),
                    px(self.height),
                    objects,
                ));
            }
            // Visual-order runs need the native bidi and wrap implementation.
            line = shape(wrap)?;
        }
        Some(RowLayout::new(
            Shaping::Native(line),
            px(self.height),
            objects,
        ))
    }
}

impl Page<'_> {
    pub(super) fn shape(
        &self,
        (n, fragment): (usize, usize),
        mut p: Arc<Projection>,
        mut style: TextStyle,
        layouts: &mut cache::LayoutCache,
        cache: &mut MediaCache,
        w: &Window,
    ) -> Option<Visible> {
        let mut objects = Objects::new(self, style, p.row.header || p.row.heading > 0, w);
        let (mut images, centered) = if p.objects().len() == 0 {
            (Vec::new(), false)
        } else {
            objects.resolve(&mut p, |key| cache.get(key))
        };
        style.wrap &= !centered;
        let mut shape = |p: &Arc<Projection>, images: &[PlacedImage], native: bool| {
            layouts.layout(n, fragment, p, style, images, |prior| {
                style.layout(self, p, images, native, prior, w)
            })
        };
        let layout = if let Some(layout) = shape(&p, &images, false) {
            layout
        } else if images.is_empty() {
            return None;
        } else {
            objects.native_fallback(&mut p, &mut images);
            shape(&p, &images, true)?
        };
        let indent = if centered {
            (style.available - f32::from(images[0].layout.advance)) * 0.5
        } else {
            0.
        };
        Some(Visible {
            n,
            content: p,
            layout,
            images,
            origin: pt(indent, 0.),
            bottom: px(0.),
            cell: None,
        })
    }
}

impl Visible {
    pub(super) fn paint(
        &self,
        page: &Page<'_>,
        mask: Bounds<Pixels>,
        pair: Option<[usize; 2]>,
        w: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let row = self;
        let origin = self.origin;
        let theme = page.theme;
        let first_height = row.layout.line(0).height;
        let align = self.cell.map_or(TextAlign::Left, |cell| cell.align);
        let mut caret = None;
        w.with_content_mask(Some(ContentMask { bounds: mask }), |w| {
            let visible = if row.layout.wrap_boundaries.is_empty() {
                0..1
            } else {
                let clip = w.content_mask().bounds;
                row.layout.line_at(clip.top() - origin.y)
                    ..row.layout.line_at(clip.bottom() - origin.y) + 1
            };
            match &row.layout.text {
                Shaping::Native(line) => {
                    let _ = line.paint_background(origin, first_height, align, None, w, cx);
                }
                Shaping::Inline(layout) => layout.background(row, &visible, theme, w),
            }
            if let Some(pair) = pair {
                for b in pair {
                    if (row.content.start..row.content.end).contains(&b) {
                        let bounds = row.caret_bounds(b);
                        let p = bounds.origin;
                        let end = row.position(b + 1);
                        w.paint_quad(fill(
                            Bounds::new(p, size((end.x - p.x).max(px(2.)), bounds.size.height)),
                            rgba(0xd9775740),
                        ));
                    }
                }
            }
            let notes = page.annotations;
            let start = notes.partition_point(|item| item.through <= row.content.start);
            let annotations = notes[start..]
                .iter()
                .take_while(|item| item.range.start < row.content.end)
                .map(|item| (item.range.clone(), Some(item)));
            let selected = page
                .selections
                .iter()
                .map(|s| s.range())
                .chain(page.highlight.clone())
                .chain(page.marked.clone())
                .map(|r| (r, None));
            for (selection, annotation) in annotations.chain(selected) {
                if selection.is_empty()
                    || selection.end <= row.content.start
                    || selection.start > row.content.end
                {
                    continue;
                }
                let (first, start_x) = row.visual_coords(row.content.visible(selection.start));
                let ends_here =
                    annotation.is_some() || row.cell.is_some() || selection.end <= row.content.end;
                let (last, end_x) = if ends_here {
                    row.visual_coords(row.content.visible(selection.end))
                } else {
                    (row.layout.wrap_boundaries.len(), mask.right())
                };
                for line in first.max(visible.start)..(last + 1).min(visible.end) {
                    let sx = if line == first {
                        start_x
                    } else {
                        origin.x + row.align_offset(line)
                    };
                    let ex = if line == last {
                        if line > first && end_x == sx {
                            break;
                        }
                        end_x
                    } else if row.cell.is_some() || annotation.is_some() {
                        origin.x + row.align_offset(line) + row.layout.line_width(line)
                    } else {
                        mask.right()
                    };
                    let metrics = row.layout.line(line);
                    let sy = origin.y + metrics.top;
                    let sel =
                        Bounds::new(point(sx, sy), size((ex - sx).max(px(2.)), metrics.height));
                    if let Some(mark) = annotation {
                        w.paint_quad(fill(sel, rgba((mark.color << 8) | 0x56)));
                        if mark.underline {
                            w.paint_quad(fill(
                                Bounds::new(
                                    point(sx, sel.bottom() - px(2.)),
                                    size(sel.size.width, px(1.5)),
                                ),
                                rgba((mark.color << 8) | 0xcc),
                            ));
                        }
                        continue;
                    }
                    w.paint_quad(fill(
                        sel,
                        rgba(if page.highlight.as_ref() == Some(&selection) {
                            0xd9775755
                        } else {
                            0x8ea4ff55
                        }),
                    ));
                }
            }
            let mut glyphs = |w: &mut Window| match &row.layout.text {
                Shaping::Native(line) => {
                    let _ = line.paint(origin, first_height, align, None, w, cx);
                }
                Shaping::Inline(layout) => layout.paint(row, &visible, w),
            };
            #[cfg(violet_text_layers)]
            {
                // An intrinsic label is independent of grid alignment only
                // on the left. Do not cache centered/right-aligned cells,
                // mixed content, or cells whose wraps may be clipped.
                static LABELS: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
                    std::env::var_os("VIOLET_CELL_REPLAY").is_none_or(|v| v != "0")
                });
                let label = row.cell.is_some()
                    && matches!(align, TextAlign::Left)
                    && row.layout.wrap_boundaries.is_empty()
                    && matches!(row.layout.text, Shaping::Native(_))
                    && *LABELS;
                if row.cell.is_none() || label {
                    w.paint_cached_text(&row.layout, origin, first_height, glyphs);
                    row.prepare_after_edit(page, w, cx);
                } else {
                    glyphs(w);
                }
            }
            #[cfg(not(violet_text_layers))]
            glyphs(w);
            if !row.images.is_empty() {
                match &row.layout.text {
                    Shaping::Inline(layout) => layout.paint_objects(row, &visible, w),
                    Shaping::Native(_) => {
                        for image in &row.images {
                            let (line, x) = row.visual_coords(image.layout.index);
                            image.paint(row, line, x, w);
                        }
                    }
                }
            }
            if page.focus && page.mode != Mode::Reading {
                for s in page.selections {
                    if row.contains(s.head) {
                        let bounds = row.caret_bounds(s.head);
                        let c = Bounds::new(
                            bounds.origin + pt(0., 2.),
                            size(px(1.8), bounds.size.height - px(4.)),
                        );
                        w.paint_quad(fill(c, rgb(theme.accent)));
                        caret = Some(c);
                    }
                }
            }
        });
        caret
    }
}

#[cfg(violet_text_layers)]
impl Visible {
    fn prepare_after_edit(&self, page: &Page<'_>, window: &mut Window, cx: &App) {
        if page.mode == Mode::Source
            && page.focus
            && page.marked.is_none()
            && !self.layout.wrap_boundaries.is_empty()
            && page.pending.single_line() == Some(self.n)
            && let Some(caret) = page.selections.last().map(|s| s.head)
            && self.contains(caret)
        {
            window.prepare_glyph_variants(
                &self.layout.unwrapped_layout,
                &self.content.text,
                self.content.visible(caret),
                cx,
            );
        }
    }
}
