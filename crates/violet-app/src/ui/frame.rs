//! Window controls, activity bar and no-document actions.
use super::*;
use crate::workbench::{OUTLINE, RAIL};

pub(super) fn mark(size: f32) -> impl IntoElement {
    draw_mark(
        "brand-f-plus",
        size,
        include_bytes!("../../../../assets/brand/strelitzia.svg"),
    )
}

fn title_mark(compact: bool, dark: bool) -> impl IntoElement {
    // Both silhouettes share a 24px slot. Keep the artwork in the cache key
    // so a resize or appearance change cannot reuse the previous pixels.
    let (key, svg): (&'static str, &'static [u8]) = match (compact, dark) {
        (false, _) => (
            "brand-f-plus-small",
            include_bytes!("../../../../assets/brand/strelitzia-small.svg"),
        ),
        (true, true) => (
            "brand-b3-dark",
            include_bytes!("../../../../assets/brand/strelitzia-b3-dark.svg"),
        ),
        (true, false) => (
            "brand-b3-light",
            include_bytes!("../../../../assets/brand/strelitzia-b3-light.svg"),
        ),
    };
    draw_mark(key, 24., svg)
}

fn draw_mark(key: &'static str, size: f32, svg: &'static [u8]) -> impl IntoElement {
    canvas(
        move |_, w, _| {
            let side = (size * w.scale_factor()).round().clamp(1., 256.) as u32;
            // One image per visible placement. Moving to another DPI discards
            // the old raster, as does closing the welcome page or dialog.
            w.with_global_id((key, size as u32).into(), |id, w| {
                w.with_element_state(id, |last: Option<Arc<gpui::RenderImage>>, _| {
                    let image = last
                        .filter(|img| img.size(0).width.0 == side as i32)
                        .unwrap_or_else(|| {
                            violet_editor::Bitmap::square_icon(svg, side)
                                .expect("embedded Strelitzia drawing")
                                .image
                        });
                    (image.clone(), image)
                })
            })
        },
        |bounds, image, w, _| {
            let _ = w.paint_image(bounds, bounds, Default::default(), image, 0, false);
        },
    )
    .size(px(size))
    .flex_shrink_0()
}

fn drag_region() -> Div {
    space()
        .h_full()
        .when(cfg!(windows), |d| {
            d.window_control_area(gpui::WindowControlArea::Drag)
        })
        .on_mouse_down(MouseButton::Left, |e, w, _| {
            if e.click_count == 2 {
                w.zoom_window()
            } else {
                w.start_window_move()
            }
        })
}
impl Violet {
    pub(super) fn wordmark(&self, size: f32) -> Div {
        div()
            .font_family(self.fonts.serif.family.clone())
            .text_size(px(size))
            .text_color(rgb(self.theme.text))
            .child("Strelitzia")
    }

    pub(super) fn titlebar(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let width = self.docks.frame.width;
        let compact = width < 890.;
        let has_doc = !self.panes.is_empty();
        let mini = width < 640.;
        let quick = self.hint("quick", "Files and commands");
        let menu = self.hint("menu", "Main menu");
        row()
            .h(px(38.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                row()
                    .id("brand-menu")
                    .cursor_pointer()
                    .h(px(30.))
                    .px_1()
                    .gap_1()
                    .rounded(px(5.))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(title_mark(compact, t.dark))
                    .when(!mini, |d| d.child(self.wordmark(20.).ml_1()))
                    .child(icon(Icon::ChevronDown, 13.).text_color(rgb(t.muted)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(menu.clone(), t)).into())
                    .on_click(
                        cx.listener(|v, _, _, cx| v.show_app_menu(commands::Group::File, cx)),
                    ),
            )
            .when(!mini && has_doc, |d| {
                d.child(
                    self.tool("back", Icon::ArrowLeft, false, cx)
                        .when(self.pane().back.is_empty(), |b| {
                            b.opacity(0.38).cursor_default()
                        }),
                )
                .child(
                    self.tool("forward", Icon::ArrowRight, false, cx)
                        .when(self.pane().forward.is_empty(), |b| {
                            b.opacity(0.38).cursor_default()
                        }),
                )
            })
            .child(drag_region())
            .child(
                row()
                    .id("open-quick")
                    .rounded(px(5.))
                    .h(px(26.))
                    .w(px((width * 0.34).min(520.)))
                    .min_w_0()
                    .bg(rgb(t.raised))
                    .text_color(rgb(t.muted))
                    .text_size(px(13.))
                    .gap_2()
                    .px_2()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .tooltip(move |_, cx| cx.new(|_| Tip(quick.clone(), t)).into())
                    .on_click(cx.listener(|v, _, w, cx| v.command("quick", w, cx)))
                    .child(icon(Icon::Search, 14.))
                    .child(space().truncate().child(self.tr(if compact {
                        "Quick open"
                    } else {
                        "Files and commands"
                    })))
                    .when(!mini, |d| {
                        d.child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(t.faint))
                                .child(self.keys_label("quick")),
                        )
                    }),
            )
            .child(drag_region())
            .when(!compact, |d| {
                d.child(self.tool(
                    "theme",
                    if t.dark { Icon::Sun } else { Icon::Moon },
                    false,
                    cx,
                ))
            })
            .when(has_doc, |d| {
                d.child(if width >= 1000. {
                    self.text_tool(
                        "outline",
                        "Outline",
                        Icon::PanelRight,
                        self.docks.outline,
                        cx,
                    )
                } else {
                    self.tool("outline", Icon::PanelRight, self.docks.outline, cx)
                })
            })
            .when(!mini, |d| {
                d.child(self.text_tool("commands", "Commands", Icon::Command, false, cx))
            })
            .child(div().w(px(1.)).h(px(15.)).mx_1().bg(rgb(t.line)))
            .child(
                action("min", Icon::Minus, self.tr("Minimize"), t, false)
                    .on_click(|_, w, _| w.minimize_window()),
            )
            .child(
                action("zoom", Icon::Square, self.tr("Maximize"), t, false)
                    .on_click(|_, w, _| w.zoom_window()),
            )
            .child(self.tool("quit", Icon::X, false, cx))
    }
    pub(super) fn rail(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let compact = self.docks.frame.height < 405.;
        let mut bar = div()
            .id("activity")
            .w(px(RAIL))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .py_1()
            .gap_1()
            .bg(rgb(t.panel))
            .border_r_1()
            .border_color(rgb(t.line));
        for (id, label, side) in [
            ("files", "Files", Some(Side::Files)),
            ("search", "Search", Some(Side::Review)),
            ("git", "Git", Some(Side::Git)),
            ("remote", "Remote", Some(Side::Remote)),
            ("modules", "Modules", Some(Side::Modules)),
            ("settings", "Settings", None),
        ] {
            if id == "modules" {
                bar = bar.child(div().flex_1())
            }
            let meta = commands::spec(id).unwrap();
            let active = side.is_some_and(|s| {
                self.docks.visible()
                    && (s == self.docks.side || s == Side::Git && self.docks.side == Side::History)
            }) || id == "settings" && self.settings.row.is_some();
            let title = self.hint(id, meta.label);
            let label = if self.chinese() {
                self.tr(label)
            } else {
                match id {
                    "modules" => "Mods",
                    "settings" => "Prefs",
                    "remote" => "SSH",
                    _ => label,
                }
            };
            bar = bar.child(
                row()
                    .id(id)
                    .relative()
                    .cursor_pointer()
                    .w_full()
                    .h(px(if compact { 32. } else { 50. }))
                    .justify_center()
                    .when(active, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left_0()
                                .h(relative(0.76))
                                .w(px(3.))
                                .bg(rgb(t.link))
                                .rounded(px(2.)),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .w(px(39.))
                            .h_full()
                            .rounded(px(5.))
                            .text_color(rgb(if active { t.link } else { t.muted }))
                            .when(active, |d| d.bg(rgb(t.active)))
                            .when(!active, |d| {
                                d.hover(move |d| d.bg(rgb(t.hover)).text_color(rgb(t.text)))
                            })
                            .child(icon(meta.icon, 20.))
                            .when(!compact, |d| {
                                d.child(
                                    div()
                                        .text_size(px(if self.chinese() { 11. } else { 10. }))
                                        .line_height(px(15.))
                                        .child(label),
                                )
                            }),
                    )
                    .tooltip(move |_, cx| cx.new(|_| Tip(title.clone(), t)).into())
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if active && side.is_some() {
                            v.dismiss();
                            v.docks.toggle_left();
                            cx.notify()
                        } else if id == "search"
                            && (!v.review.query.needle.is_empty()
                                || v.review.query.replacement.is_some())
                            && v.review.navigation.is_none()
                        {
                            v.dismiss();
                            v.docks.show(Side::Review);
                            v.focus_review(0, cx);
                            cx.notify()
                        } else {
                            v.command(id, w, cx)
                        }
                    })),
            );
        }
        bar
    }

    pub(super) fn drawer(&self, left: bool, cx: &Context<Self>) -> Div {
        let t = self.theme;
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.dismiss();
                    v.docks.close_drawers();
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(
                self.input_surface(div(), cx)
                    .absolute()
                    .h_full()
                    .bg(rgb(t.panel))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(left, |d| {
                        d.left_0()
                            .w(px(self.docks.frame.left))
                            .child(self.panel(Slot::Side, cx))
                    })
                    .when(!left, |d| {
                        d.right_0()
                            .w(px(OUTLINE))
                            .child(self.panel(Slot::Outline, cx))
                    }),
            )
    }
}
