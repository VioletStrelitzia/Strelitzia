//! These are budget estimates, not process or device memory measurements.
use super::*;

fn bytes(n: usize) -> String {
    if n >= 1 << 20 {
        format!("{:.1} MiB", n as f64 / 1048576.)
    } else if n >= 1024 {
        format!("{:.1} KiB", n as f64 / 1024.)
    } else {
        format!("{n} B")
    }
}

impl Violet {
    pub(super) fn memory_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let total = self.memory_totals();
        let cn = self.chinese();
        let mut panel = div().flex().flex_col().flex_1().min_h_0().gap_1().child(
            row()
                .px_2()
                .h(px(30.))
                .gap_2()
                .child(
                    space()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.tr("Document memory")),
                )
                .child(self.tool("memory", Icon::RefreshCw, false, cx)),
        );
        for (label, value) in [
            ("Text", total.text),
            ("Undo and redo", total.history),
            ("Syntax and projections", total.derived),
            ("Visible layouts", total.layout),
            ("Shared images", total.images),
            ("PDF and zoom tiles", total.tiles),
            ("Texture estimate", total.images + total.tiles),
        ] {
            panel = panel.child(
                row()
                    .px_2()
                    .h(px(20.))
                    .text_size(px(12.))
                    .child(
                        space()
                            .truncate()
                            .text_color(rgb(t.muted))
                            .child(self.tr(label)),
                    )
                    .child(bytes(value)),
            );
        }
        panel = panel.child(
            div()
                .p_2()
                .text_size(px(11.))
                .text_color(rgb(t.faint))
                .child(if cn {
                    "正文为原文长度，其余为预算估算。纹理可能共用，不可相加。"
                } else {
                    "Logical text bytes and cache estimates. Textures can be shared. Do not sum."
                }),
        );
        panel.child(
            uniform_list(
                "resource-report",
                self.tabs.len(),
                cx.processor(move |v, range: Range<usize>, _, cx| {
                    range
                        .filter_map(|i| {
                            let path = v.tabs.get(i)?.clone();
                            let detail = if let Some(file) = v.docs.get(&path) {
                                let m = v.memory_for(&path, file);
                                format!(
                                    "{} · {} · {} · {}",
                                    bytes(m.text),
                                    bytes(m.history),
                                    bytes(m.derived),
                                    bytes(m.layout)
                                )
                            } else {
                                v.tr("Not loaded").to_owned()
                            };
                            Some(
                                div()
                                    .id(("memory-tab", i))
                                    .w(px((v.side_width - 14.).max(122.)))
                                    .h(px(54.))
                                    .px_2()
                                    .py_1()
                                    .cursor_pointer()
                                    .rounded(px(5.))
                                    .hover(move |d| d.bg(rgb(t.hover)))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(13.))
                                            .child(v.tab_title(&path)),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(11.))
                                            .text_color(rgb(t.muted))
                                            .child(detail),
                                    )
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        v.switch(path.clone(), None, false, true);
                                        cx.notify()
                                    })),
                            )
                        })
                        .collect()
                }),
            )
            .flex_1()
            .min_h_0(),
        )
    }
}
