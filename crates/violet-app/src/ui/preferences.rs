use super::*;
use crate::settings::OPTIONS;

impl Violet {
    pub(super) fn settings_button(&self, cx: &Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        row()
            .id("settings")
            .h(px(28.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .rounded(px(5.))
            .cursor_pointer()
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .hover(move |d| d.bg(rgb(t.hover)).text_color(rgb(t.text)))
            .tooltip(move |_, cx| {
                cx.new(|_| Tip("设置 / Settings · 中文 / English".into(), t))
                    .into()
            })
            .on_click(cx.listener(|v, _, w, cx| v.command("settings", w, cx)))
            .child(icon(Icon::Settings, 15.))
            .child(self.tr("Settings"))
    }

    pub(super) fn preferences(&self, selected: usize, height: f32, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let close =
            |v: &mut Violet, _: &gpui::MouseDownEvent, w: &mut Window, cx: &mut Context<Violet>| {
                v.dismiss();
                w.notify_text_input_changed(&v.focus);
                cx.stop_propagation();
                cx.notify();
            };
        let header = row()
            .h(px(42.))
            .px_3()
            .gap_2()
            .flex_shrink_0()
            .child(icon(Icon::Settings, 16.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.tr("Settings")),
            )
            .child(space())
            .child(
                action("settings-close", Icon::X, self.tr("Close"), t, false)
                    .on_mouse_down(MouseButton::Left, cx.listener(close)),
            );
        let rows = OPTIONS.iter().enumerate().map(|(i, &(label, choices))| {
            let current = self.setting_value(i);
            let mut line = row()
                .h(px(43.))
                .px_2()
                .gap_2()
                .flex_shrink_0()
                .rounded(px(5.))
                .when(selected == i, |d| d.bg(rgb(t.panel)))
                .child(
                    icon(
                        [
                            Icon::Languages,
                            Icon::Palette,
                            Icon::Columns2,
                            Icon::History,
                        ][i],
                        15.,
                    )
                    .text_color(rgb(if i == selected {
                        t.link
                    } else {
                        t.muted
                    })),
                )
                .child(self.tr(label))
                .child(space());
            if choices.is_empty() {
                line = line.child(
                    row()
                        .id("restore-session")
                        .w(px(36.))
                        .h(px(21.))
                        .px(px(3.))
                        .cursor_pointer()
                        .rounded(px(11.))
                        .bg(rgb(if current == 1 { t.link } else { t.faint }))
                        .when(current == 1, |d| d.justify_end())
                        .child(div().size(px(15.)).rounded(px(8.)).bg(rgb(0xffffff)))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            v.choose_setting(i, 1 - current, w);
                            cx.notify();
                        })),
                );
            } else {
                line = line.child(row().rounded(px(6.)).p(px(2.)).bg(rgb(t.raised)).children(
                    choices.iter().enumerate().map(|(j, &name)| {
                        row()
                            .id((name, i))
                            .w(px(if i == 0 { 88. } else { 75. }))
                            .h(px(25.))
                            .justify_center()
                            .text_size(px(13.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .text_color(rgb(t.muted))
                            .when(j == current, |d| {
                                d.bg(rgb(t.active))
                                    .text_color(rgb(t.link))
                                    .font_weight(FontWeight::SEMIBOLD)
                            })
                            .when(j != current, |d| {
                                d.hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text)))
                            })
                            .child(self.tr(name))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.choose_setting(i, j, w);
                                cx.notify();
                            }))
                    }),
                ));
            }
            line
        });
        let footer = row()
            .h(px(42.))
            .px_3()
            .gap_2()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(t.line))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .when(self.settings.pending != 0, |d| d.child(self.tr("Saving…")))
            .when(
                self.settings.error.is_some() && self.settings.pending == 0,
                |d| d.child(self.tr("Only applied to this window")),
            )
            .child(
                row()
                    .id("modules-link")
                    .gap_1()
                    .px_1()
                    .h(px(28.))
                    .text_color(rgb(t.link))
                    .cursor_pointer()
                    .child(icon(Icon::Package, 14.))
                    .child(self.tr("Offline modules"))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.open_modules();
                        cx.notify()
                    })),
            )
            .child(space())
            .child(
                row()
                    .id("open-config")
                    .gap_1()
                    .px_2()
                    .h(px(28.))
                    .rounded(px(5.))
                    .text_color(rgb(t.link))
                    .cursor_pointer()
                    .when(selected == OPTIONS.len(), |d| d.bg(rgb(t.active)))
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .child(icon(Icon::FileCode, 14.))
                    .child(self.tr("Open settings.toml"))
                    .on_click(cx.listener(|v, _, w, cx| {
                        v.choose_setting(OPTIONS.len(), 0, w);
                        cx.notify();
                    })),
            );
        let panel = div()
            .id("preferences")
            .flex()
            .flex_col()
            .w(px(448.))
            .max_h(px(height - 16.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(t.line))
            .shadow_lg()
            .bg(rgb(t.paper))
            .occlude()
            .overflow_y_scroll()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(header)
            .child(div().px_2().pb_2().flex_shrink_0().children(rows))
            .when_some(self.settings.error, |d, error| {
                d.child(
                    div()
                        .px_4()
                        .pb_2()
                        .text_size(px(13.))
                        .text_color(rgb(t.accent))
                        .child(self.tr(error)),
                )
            })
            .child(footer);
        div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .occlude()
            .bg(rgba(0x00000033))
            .on_mouse_down(MouseButton::Left, cx.listener(close))
            .child(panel)
    }
}
