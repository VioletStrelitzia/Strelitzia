//! A bounded, virtualized output area. Collapsing it keeps stop accessible.
use super::*;

impl Violet {
    pub(super) fn console_panel(&self, c: &run::Console, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let compact = self.docks.frame.center < 580.;
        let h = (self.docks.frame.height * 0.26).clamp(104., 290.);
        let hint = c.command.clone();
        let stage = self.tr(c.stage);
        let status = if let Some(code) = c.exit {
            format!("{stage} {code}")
        } else {
            stage.to_owned()
        };
        let mut header = row()
            .px_1()
            .gap_1()
            .flex_shrink_0()
            .h(px(32.))
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .child(self.tool(
                "run-output",
                if c.expanded {
                    Icon::ChevronDown
                } else {
                    Icon::ChevronUp
                },
                false,
                cx,
            ))
            .child(
                space()
                    .id("run-source")
                    .truncate()
                    .child(c.title.clone())
                    .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into()),
            )
            .child(
                div()
                    .text_color(rgb(if c.stage == "Stopped" {
                        t.faint
                    } else if c.failed {
                        t.error
                    } else if c.running() {
                        t.focus
                    } else {
                        t.success
                    }))
                    .child(status),
            );
        if c.accepts_input() {
            header = header
                .child(if compact {
                    self.tool("run-input", Icon::CornerDownLeft, false, cx)
                } else {
                    self.text_tool("run-input", "Input", Icon::CornerDownLeft, false, cx)
                })
                .child(self.tool("run-eof", Icon::LogOut, false, cx));
        }
        if !compact && c.output.clipped {
            header = header.child(self.tr("Output truncated"));
        }
        if !compact || c.expanded {
            header = header
                .child(self.tool("run-copy", Icon::Copy, false, cx))
                .child(self.tool("run-clear", Icon::Trash2, false, cx));
        }
        header = header.child(if c.running() {
            self.tool("stop-run", Icon::Square, true, cx)
        } else {
            action("run-close", Icon::X, self.tr("Close"), t, false)
                .on_click(cx.listener(|v, _, w, cx| v.command("run-close", w, cx)))
        });
        let panel = div()
            .flex()
            .flex_col()
            .w_full()
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.panel))
            .child(header);
        if !c.expanded {
            return panel;
        }
        let list = uniform_list(
            "run-lines",
            c.output.lines.len(),
            cx.processor(move |v, range: Range<usize>, _, _| {
                range
                    .filter_map(|i| {
                        let (error, s) = v.console.as_ref()?.output.lines.get(i)?;
                        Some(
                            div()
                                .h(px(21.))
                                .line_height(px(21.))
                                .px_3()
                                .whitespace_nowrap()
                                .text_color(rgb(if *error { t.error } else { t.text }))
                                .child(s.clone()),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&c.scroll)
        .with_horizontal_sizing_behavior(gpui::ListHorizontalSizingBehavior::Unconstrained)
        .flex_1()
        .w_full();
        panel.h(px(h)).child(
            div()
                .flex()
                .flex_col()
                .min_h_0()
                .flex_1()
                .font(self.fonts.mono.clone())
                .text_size(px(13.))
                .child(list),
        )
    }
}
