//! Window controls, activity bar and no-document actions.
use super::*;
use crate::workbench::{OUTLINE, RAIL};

pub(super) fn mark(size: f32) -> impl IntoElement {
    fn asset(svg: &[u8]) -> Arc<gpui::RenderImage> {
        Asset::new(
            &violet_document::Media::Image("strelitzia.svg".into()),
            Path::new(""),
            false,
            0.,
        )
        .decode_bytes(svg)
        .expect("embedded Strelitzia drawing")
        .image
    }
    static SMALL: LazyLock<Arc<gpui::RenderImage>> = LazyLock::new(|| {
        asset(include_bytes!(
            "../../../../assets/brand/strelitzia-small.svg"
        ))
    });
    static LARGE: LazyLock<Arc<gpui::RenderImage>> =
        LazyLock::new(|| asset(include_bytes!("../../../../assets/brand/strelitzia.svg")));
    gpui::img(if size <= 24. {
        SMALL.clone()
    } else {
        LARGE.clone()
    })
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
    pub(super) fn titlebar(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let width = self.docks.frame.width;
        let compact = width < 800.;
        let mini = width < 640.;
        let quick = self.hint("quick", "Open file by name");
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
                    .child(mark(24.))
                    .when(!mini, |d| {
                        d.child(
                            div()
                                .ml_1()
                                .font_family(self.fonts.serif.family.clone())
                                .text_size(px(20.))
                                .text_color(rgb(t.text))
                                .child("Strelitzia"),
                        )
                    })
                    .child(icon(Icon::ChevronDown, 13.).text_color(rgb(t.muted)))
                    .on_click(
                        cx.listener(|v, _, _, cx| v.show_app_menu(commands::Group::File, cx)),
                    ),
            )
            .when(!mini, |d| {
                d.child(self.tool("back", Icon::ArrowLeft, false, cx))
                    .child(self.tool("forward", Icon::ArrowRight, false, cx))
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
                        "Open file"
                    } else {
                        "Search files or type > for commands"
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
            .child(self.tool("outline", Icon::PanelRight, self.docks.outline, cx))
            .when(!mini, |d| d.child(self.settings_button(cx)))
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
                            .child(icon(meta.icon, 18.))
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
                        } else if id == "search" && !v.review.hits.is_empty() {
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

    pub(super) fn home(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let compact = self.docks.frame.height < 570.;
        let width = (self.docks.frame.center - 40.).clamp(270., 420.);
        let mut page = div()
            .flex()
            .flex_col()
            .w(px(width))
            .mx_auto()
            .py(px(if compact { 16. } else { 40. }))
            .text_color(rgb(t.muted))
            .child(
                row()
                    .gap_3()
                    .mb_2()
                    .child(mark(if compact { 36. } else { 56. }))
                    .child(
                        div()
                            .font_family(self.fonts.serif.family.clone())
                            .text_color(rgb(t.text))
                            .text_size(px(if compact { 28. } else { 38. }))
                            .line_height(px(52.))
                            .child("Strelitzia"),
                    ),
            )
            .child(
                div()
                    .mb_4()
                    .text_color(rgb(t.faint))
                    .text_size(px(13.))
                    .child(self.tr("A lightweight personal editing workstation for the AI era.")),
            );
        for (id, label) in [
            ("scratch", "New blank document"),
            ("open", "Open file"),
            ("folder", "Open folder"),
            ("ssh", "Connect via SSH"),
            ("search", "Search workspace"),
            ("commands", "Browse commands"),
        ] {
            let meta = commands::spec(id).unwrap();
            page = page.child(
                row()
                    .id(id)
                    .h(px(if compact { 30. } else { 36. }))
                    .rounded(px(5.))
                    .px_2()
                    .gap_3()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)).text_color(rgb(t.text)))
                    .child(icon(meta.icon, 16.).text_color(rgb(t.link)))
                    .child(space().child(self.tr(label)))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(t.faint))
                            .child(self.keys_label(id)),
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx))),
            );
        }
        if !self.navigation.recent_roots.is_empty() {
            page = page.child(
                row()
                    .mt_4()
                    .pt_3()
                    .mb_1()
                    .border_t_1()
                    .border_color(rgb(t.line))
                    .text_size(px(13.))
                    .child(self.tr("Recent workspaces"))
                    .child(space())
                    .child(self.tool("workspaces", Icon::History, false, cx)),
            );
            for (i, path) in self
                .navigation
                .recent_roots
                .iter()
                .take(4)
                .cloned()
                .enumerate()
            {
                let path_text = path.display().to_string();
                page = page.child(
                    row()
                        .id(("recent", i))
                        .px_2()
                        .gap_2()
                        .h(px(30.))
                        .rounded(px(5.))
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(t.hover)))
                        .child(icon(Icon::Folder, 14.))
                        .child(
                            div()
                                .max_w(relative(0.55))
                                .truncate()
                                .text_color(rgb(t.text))
                                .child(filename(&path)),
                        )
                        .child(
                            space()
                                .text_size(px(12.))
                                .truncate()
                                .text_color(rgb(t.faint))
                                .child(path_text.clone()),
                        )
                        .child(
                            action("forget-folder", Icon::X, self.tr("Forget folder"), t, false)
                                .on_click(cx.listener(move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    if i < v.navigation.recent_roots.len() {
                                        v.navigation.recent_roots.remove(i);
                                        if v.navigation.save_recent().is_err() {
                                            v.message = "Could not write recent folders".into()
                                        }
                                        cx.notify()
                                    }
                                })),
                        )
                        .tooltip(move |_, cx| cx.new(|_| Tip(path_text.clone(), t)).into())
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.open_recent_workspace(path.clone());
                            cx.notify()
                        })),
                );
            }
        }
        div().flex_1().h_full().flex().flex_col().child(
            div()
                .id("welcome-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .min_h_full()
                        .justify_center()
                        .child(page.flex_shrink_0()),
                ),
        )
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
                div()
                    .absolute()
                    .h_full()
                    .bg(rgb(t.panel))
                    .shadow_lg()
                    .occlude()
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
