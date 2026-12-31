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
        let mut panel = div().flex().flex_col().flex_1().min_h_0().gap_1().pt_2();
        for (label, value) in [
            ("Text", total.text),
            ("Undo and redo", total.history),
            ("Syntax and projections", total.derived),
            ("Visible layouts", total.layout),
            ("Shared images", total.images),
            ("PDF and zoom tiles", total.tiles),
            ("Page text cache", total.page_text),
            ("Workspace path index", total.path_index),
            ("Texture estimate", total.texture_bytes),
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
                    "每个标签依次列出正文、撤销、解析、排版和页图。估算不等于进程占用，纹理可能共享。"
                } else {
                    "Per tab: text, undo, analysis, layout and page images. Estimates exclude process overhead. Textures can be shared."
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
                                    "{} · {} · {} · {} · {}",
                                    bytes(m.text),
                                    bytes(m.history),
                                    bytes(m.derived),
                                    bytes(m.layout),
                                    bytes(m.tiles)
                                )
                            } else {
                                v.tr("Not loaded").to_owned()
                            };
                            Some(
                                div()
                                    .id(("memory-tab", i))
                                    .w(px((v.docks.frame.left - 14.).max(122.)))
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
