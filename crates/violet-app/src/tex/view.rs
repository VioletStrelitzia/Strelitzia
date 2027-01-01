//! Window-specific painting and input. Selection shares the final page transform.
use super::*;
use crate::icons::Icon;
use gpui::{
    ContentMask, Div, MouseButton, ScrollEvent, canvas, div, fill, point, relative, rgb, rgba,
};
impl Violet {
    fn paint_pdf_page(
        &mut self,
        standalone: bool,
        bounds: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let t = self.theme;
        let v = self;
        let Some(p) = &mut v.tex.preview else { return };
        p.viewport = [bounds.size.width.into(), bounds.size.height.into()];
        p.dpi = w.scale_factor();
        let Some(rendered) = &mut p.bitmap else {
            return;
        };
        let bmp = rendered.image.display();
        if p.pending {
            // Keep the last painted position even if navigation reset zoom/pan.
            let rect = p.bounds;
            if !rect.is_empty() {
                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                    let _ =
                        w.paint_image(rect, rect, Default::default(), bmp.image.clone(), 0, false);
                    p.tiles.paint_cached(rect, w);
                });
            }
            return;
        }
        let dims = flow::dimensions(rendered, bounds, p.zoom);
        p.position_page(dims);
        let center = point(
            (bounds.size.width - dims.width) * 0.5,
            (bounds.size.height - dims.height) * 0.5,
        );
        p.scroll.x = p
            .scroll
            .x
            .clamp(center.x.min(px(0.)), (-center.x).max(px(0.)));
        if p.continuous {
            p.layout_flow(bounds, dims.height);
        } else {
            p.scroll.y = p
                .scroll
                .y
                .clamp(center.y.min(px(0.)), (-center.y).max(px(0.)));
        }
        let rect = Bounds::new(bounds.origin + center + p.scroll, dims);
        p.bounds = rect;
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            let rendered = p.bitmap.as_mut().unwrap();
            let points = if standalone {
                (1., 1.)
            } else {
                rendered.points
            };
            let bmp = rendered.image.display();
            let base = bmp.w.max(bmp.h);
            let _ = w.paint_image(rect, rect, Default::default(), bmp.image.clone(), 0, false);
            if p.continuous {
                p.paint_neighbors(
                    v.docs
                        .get(&p.source)
                        .and_then(|d| d.reading.as_ref())
                        .map(|r| r.notes.as_ref()),
                    w,
                );
            }
            let request = v.tex.request;
            p.tiles.settle = p.motion.settle(Instant::now(), p.viewport[1]);
            p.tiles.paint(rect, bounds, base, w, cx, move |v, key| {
                if request != v.tex.request {
                    return;
                }
                let Some(p) = v.tex.preview.as_mut() else {
                    return;
                };
                let Some(pdf) = p.pdf.clone() else { return };
                let page = p.page;
                p.tiles.submit(key, &v.jobs, move |token| {
                    let tile = if token.stopped() {
                        Err(String::new())
                    } else {
                        pdf.render_tile(page, key, &token)
                            .map_err(|e| e.to_string())
                    };
                    Event::Typeset(Update::Tile(request, key, token, tile))
                });
            });
            if let Some(reader) = v.docs.get(&p.source).and_then(|d| d.reading.as_deref()) {
                annotations::paint(p.page - 1, &p.region, &reader.notes, rect, bounds, w);
            }
            p.text.paint(rect, w);
            if let Some((x, y)) = p.marker {
                let (width, height) = points;
                let pos = rect.origin + point(dims.width * (x / width), dims.height * (y / height));
                if standalone {
                    w.paint_quad(fill(
                        Bounds::new(
                            point(rect.left() + px(3.), pos.y - px(10.)),
                            size(px(3.), px(20.)),
                        ),
                        rgb(t.accent),
                    ));
                    return;
                }
                w.paint_quad(fill(
                    Bounds::new(
                        point(rect.origin.x, pos.y - px(11.)),
                        size(rect.size.width, px(15.)),
                    ),
                    rgba(0xd9775744),
                ));
                w.paint_quad(fill(
                    Bounds::new(point(pos.x, pos.y - px(11.)), size(px(2.), px(15.))),
                    rgb(t.accent),
                ));
            }
        });
    }
    fn pdf_toolbar(
        &self,
        preview: &Preview,
        standalone: bool,
        index: usize,
        cx: &Context<Self>,
    ) -> Div {
        let t = self.theme;
        let width = if standalone {
            self.pane_width(index)
        } else {
            self.docks.frame.center * 0.5
        };
        let busy = if standalone {
            preview.pdf.is_none() && preview.error.is_none()
        } else {
            self.tex.running
        };
        let progress = match (standalone, busy, preview.pending) {
            (true, true, _) => self.tr("Opening PDF…"),
            (false, true, _) => self.tr("Building…"),
            (_, false, true) => self.tr("Loading page…"),
            _ => "",
        };
        let mut bar = div()
            .flex()
            .items_center()
            .h(px(34.))
            .px_1()
            .gap_1()
            .flex_shrink_0()
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .bg(rgb(t.paper))
            .overflow_hidden()
            .child(self.tool("pdf-prev", Icon::ChevronLeft, false, cx))
            .when_some(preview.pdf.as_ref(), |s, pdf| {
                if standalone {
                    s.child(self.unit_button(preview.page, pdf.pages, false, cx))
                } else {
                    s.child(format!("{} / {}", preview.page, pdf.pages))
                }
            })
            .child(self.tool("pdf-next", Icon::ChevronRight, false, cx))
            .when(standalone, |s| {
                s.child(if width > 960. {
                    self.text_tool(
                        "pdf-flow",
                        "Continuous scrolling",
                        Icon::Layers,
                        preview.continuous,
                        cx,
                    )
                } else {
                    self.tool("pdf-flow", Icon::Layers, preview.continuous, cx)
                })
            })
            .child(div().flex_1().min_w_0().truncate().child(progress));
        let width = width
            - if !standalone {
                0.
            } else if width <= 960. {
                32.
            } else if self.chinese() {
                92.
            } else {
                160.
            };
        bar = bar
            .when(width > 390., |s| {
                s.child(self.tool("pdf-find", Icon::Search, false, cx))
            })
            .when(width > 508., |s| {
                s.child(self.tool("pdf-contents", Icon::ListTree, false, cx))
            })
            .child(if width > 650. {
                self.text_tool(
                    "pdf-select",
                    "Select text",
                    Icon::TextSelect,
                    preview.text.enabled,
                    cx,
                )
            } else {
                self.tool("pdf-select", Icon::TextSelect, preview.text.enabled, cx)
            });
        if standalone {
            bar = bar.child(if width > 650. {
                self.text_tool(
                    "pdf-region",
                    "Area",
                    Icon::Square,
                    !preview.text.enabled,
                    cx,
                )
            } else {
                self.tool("pdf-region", Icon::Square, !preview.text.enabled, cx)
            });
            bar = self.annotation_tools(
                bar,
                width > if self.chinese() { 790. } else { 895. },
                width > 490.,
                cx,
            );
        }
        for (id, sym) in [
            ("pdf-out", Icon::Minus),
            ("pdf-fit", Icon::Maximize),
            ("pdf-in", Icon::Plus),
            ("pdf-close", Icon::X),
        ] {
            let cutoff = match id {
                "pdf-close" => 0.,
                "pdf-fit" => 518.,
                _ => 425.,
            };
            if width > cutoff {
                bar = bar.child(self.tool(id, sym, false, cx));
            }
        }
        bar
    }
    pub(crate) fn pdf_pane(&self, standalone: bool, index: usize, cx: &Context<Self>) -> Div {
        let preview = self.tex.preview.as_ref().unwrap();
        let t = self.theme;
        let owner = self.panes[index].id;
        let bar = self
            .pdf_toolbar(preview, standalone, index, cx)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, _, w, cx| {
                    if v.panes.get(index).is_some_and(|p| p.id == owner)
                        && v.active != index
                        && v.ime.is_none()
                    {
                        v.active = index;
                        v.focus.focus(w, cx);
                        cx.notify();
                    }
                }),
            );
        let entity = cx.entity();
        let page = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                entity.update(cx, |v, cx| {
                    if v.panes.get(index).is_some_and(|pane| pane.id == owner)
                        && v.showing_pdf(&v.panes[index].path)
                    {
                        v.paint_pdf_page(standalone, bounds, w, cx);
                    }
                });
            },
        )
        .size_full();
        let mut panel = div()
            .flex()
            .flex_col()
            .min_w_0()
            .h_full()
            .bg(rgb(t.panel))
            .overflow_hidden()
            .min_w_0()
            .when(standalone && index == 0 && self.panes.len() > 1, |d| {
                d.w(relative(self.split))
            })
            .when(standalone && (index > 0 || self.panes.len() == 1), |d| {
                d.flex_1()
            })
            .when(!standalone, |d| {
                d.w(relative(0.5))
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(rgb(t.line))
            })
            .child(bar);
        if let Some(err) = &preview.error {
            let line = engine::diagnostic(err).map(|item| item.0);
            panel = panel.child(
                div()
                    .id("tex-error")
                    .text_size(px(13.))
                    .p_2()
                    .text_color(rgb(t.accent))
                    .bg(rgb(t.raised))
                    .child(err.clone())
                    .when_some(line, |d, line| {
                        d.cursor_pointer().on_click(cx.listener(move |v, _, _, cx| {
                            let path = v.pane().path.clone();
                            v.switch(path, Some(line), false, true);
                            cx.notify();
                        }))
                    }),
            );
        }
        panel.child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(page)
                .on_scroll(cx.listener(|v, e: &ScrollEvent, w, cx| {
                    if let Some(p) = &mut v.tex.preview {
                        let delta = e.delta.pixel_delta(px(30.));
                        if p.continuous && !e.modifiers.shift {
                            p.scroll.x += delta.x;
                            let before = p.page;
                            v.scroll_pdf(delta.y.into(), w);
                            if let Some(cache) = &v.chrome
                                && v.tex.preview.as_ref().is_some_and(|p| p.page == before)
                            {
                                cache.scrolled(cx);
                            } else {
                                cx.notify();
                            }
                            return;
                        }
                        if !e.modifiers.shift
                            && p.zoom <= 1.
                            && p.ready()
                            && let Some(r) =
                                v.docs.get_mut(&p.source).and_then(|d| d.reading.as_mut())
                            && r.wheel.turn(delta.y.into(), true, Instant::now())
                        {
                            let path = p.source.clone();
                            v.pdf_for(
                                path,
                                if delta.y < px(0.) {
                                    "pdf-next"
                                } else {
                                    "pdf-prev"
                                },
                                w,
                            );
                            cx.notify();
                            return;
                        }
                        if e.modifiers.shift {
                            p.scroll.x += delta.y
                        } else {
                            p.scroll += delta
                        }
                        cx.notify();
                    }
                }))
                .when(standalone || preview.text.enabled, |d| {
                    d.cursor_text().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                            if !v.panes.get(index).is_some_and(|p| p.id == owner) || v.ime.is_some()
                            {
                                return;
                            }
                            if v.active != index {
                                v.dismiss();
                                v.active = index;
                                v.focus.focus(w, cx);
                                cx.notify();
                            }
                            v.focus_at(e.position, w);
                            if v.pdf_select(e.position, true) {
                                cx.notify();
                            }
                        }),
                    )
                })
                .when(!standalone && !preview.text.enabled, |d| {
                    d.cursor_pointer().on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, e: &gpui::MouseDownEvent, _, cx| {
                            v.sync_pdf(Some(e.position));
                            cx.notify();
                        }),
                    )
                }),
        )
    }
}
