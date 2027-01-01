use super::*;
use violet_editor::Bitmap;

pub(crate) struct Enlarged {
    pub(crate) id: u64,
    source: Arc<str>,
    image: Bitmap,
    zoom: f32,
    pan: Point<Pixels>,
    drag: Option<Point<Pixels>>,
}

impl Enlarged {
    pub(crate) fn new(id: u64, source: Arc<str>, image: Bitmap) -> Self {
        Self {
            id,
            source,
            image,
            zoom: 1.,
            pan: Point::default(),
            drag: None,
        }
    }
    pub(crate) fn zoom(&mut self, factor: f32) {
        if factor == 0. {
            self.zoom = 1.;
            self.pan = Point::default();
        } else {
            let scale = (self.zoom * factor).clamp(0.4, 6.);
            self.pan *= scale / self.zoom;
            self.zoom = scale;
        }
    }
    pub(super) fn render(&self, app: &Violet, cx: &mut Context<Violet>) -> Div {
        let t = app.theme;
        let mut bar = row()
            .h(px(40.))
            .px_3()
            .gap_1()
            .bg(rgb(t.panel))
            .child("Mermaid")
            .child(space())
            .child(format!("{:.0}%", self.zoom * 100.));
        for (id, icon, label, factor) in [
            ("zoom-out", Icon::Minus, "Zoom out", 0.8),
            ("fit", Icon::Maximize, "Fit diagram", 0.),
            ("zoom-in", Icon::Plus, "Zoom in", 1.25),
            ("close-diagram", Icon::X, "Close diagram", -1.),
        ] {
            bar = bar.child(
                action(id, icon, app.tr(label), t, false).on_click(cx.listener(
                    move |v, _, _, cx| {
                        if factor < 0. {
                            v.enlarged = None;
                        } else if let Some(view) = &mut v.enlarged {
                            view.zoom(factor);
                        }
                        cx.notify();
                    },
                )),
            );
        }
        let entity = cx.entity();
        let canvas = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                entity.update(cx, |v, cx| {
                    let Some(view) = &mut v.enlarged else { return };
                    let image = &view.image;
                    let fit = ((f32::from(bounds.size.width) - 48.) / image.w)
                        .min((f32::from(bounds.size.height) - 48.) / image.h)
                        .clamp(0.01, 2.);
                    let scale = fit * view.zoom;
                    let dims = size(px(image.w * scale), px(image.h * scale));
                    let center = point(
                        (bounds.size.width - dims.width) * 0.5,
                        (bounds.size.height - dims.height) * 0.5,
                    );
                    view.pan.x = view
                        .pan
                        .x
                        .clamp(center.x.min(px(0.)), (-center.x).max(px(0.)));
                    view.pan.y = view
                        .pan
                        .y
                        .clamp(center.y.min(px(0.)), (-center.y).max(px(0.)));
                    let rect = Bounds::new(bounds.origin + center + view.pan, dims);
                    w.with_content_mask(Some(ContentMask { bounds }), |w| {
                        let _ = w.paint_image(
                            rect,
                            rect,
                            Default::default(),
                            image.image.clone(),
                            0,
                            false,
                        );
                        let id = view.id;
                        v.diagram_tiles.paint(
                            rect,
                            bounds,
                            2. * image.w.max(image.h),
                            w,
                            cx,
                            move |app, key| {
                                let Some(view) = app.enlarged.as_ref().filter(|view| view.id == id)
                                else {
                                    return;
                                };
                                let source = view.source.clone();
                                let [w, h] = key.page_size;
                                let [x, y] = key.origin;
                                let [tw, th] = key.size;
                                app.diagram_tiles.submit(key, &app.jobs, move |token| {
                                    let bitmap = if token.stopped() {
                                        Err(String::new())
                                    } else {
                                        Bitmap::diagram_tile(&source, t.dark, [w, h, x, y, tw, th])
                                            .map_err(|e| e.to_string())
                                    };
                                    Event::DiagramTile(id, key, token, bitmap)
                                });
                            },
                        );
                    });
                });
            },
        )
        .size_full();
        let area = div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .cursor_move()
            .child(canvas)
            .on_scroll(cx.listener(|v, e: &ScrollEvent, _, cx| {
                if let Some(view) = &mut v.enlarged {
                    let delta = f32::from(e.delta.pixel_delta(px(28.)).y);
                    view.zoom((delta * 0.005).exp());
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, e: &gpui::MouseDownEvent, _, cx| {
                    if let Some(view) = &mut v.enlarged {
                        view.drag = Some(e.position);
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_move(cx.listener(|v, e: &gpui::MouseMoveEvent, _, cx| {
                if let Some(view) = &mut v.enlarged {
                    if !e.dragging() {
                        view.drag = None;
                    } else if let Some(prev) = view.drag {
                        view.pan += e.position - prev;
                        view.drag = Some(e.position);
                        cx.notify();
                    }
                }
            }));
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .occlude()
            .bg(rgb(t.paper))
            .child(bar)
            .child(area)
    }
}
