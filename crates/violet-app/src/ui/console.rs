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
        if c.accepts_input() && !c.expanded {
            header = header
                .child(if compact {
                    self.tool("run-input", Icon::CornerDownLeft, false, cx)
                } else {
                    self.text_tool("run-input", "Input", Icon::CornerDownLeft, false, cx)
                })
                .child(self.tool("run-eof", Icon::LogOut, false, cx));
        }
        if !c.running() && c.started && self.same_run(&c.check) {
            header = header.child(if compact {
                action("rerun", Icon::Play, self.tr("Run again"), t, false)
                    .on_click(cx.listener(|v, _, w, cx| v.command("rerun", w, cx)))
            } else {
                self.text_tool("rerun", "Run again", Icon::Play, false, cx)
            });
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
            cx.processor(move |v, range: Range<usize>, _, cx| {
                range
                    .filter_map(|i| {
                        let console = v.console.as_ref()?;
                        let (error, s) = console.output.lines.get(i)?;
                        let loc = console.diagnostic(s);
                        Some(
                            div()
                                .id(("output", i))
                                .h(px(21.))
                                .line_height(px(21.))
                                .px_3()
                                .whitespace_nowrap()
                                .text_color(rgb(if *error { t.error } else { t.text }))
                                .when_some(loc, |row, line| {
                                    let tip = format!("{} {}", v.tr("Jump to source line"), line);
                                    row.cursor_pointer()
                                        .text_color(rgb(t.link))
                                        .hover(move |s| s.bg(rgb(t.hover)))
                                        .tooltip(move |_, cx| {
                                            cx.new(|_| Tip(tip.clone(), t)).into()
                                        })
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            v.run_line(line);
                                            cx.notify();
                                        }))
                                })
                                .child(
                                    loc.map_or_else(|| s.clone(), |line| format!("↗ {line}  {s}")),
                                ),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&c.scroll)
        .with_horizontal_sizing_behavior(gpui::ListHorizontalSizingBehavior::Unconstrained)
        .flex_1()
        .w_full();
        panel
            .h(px(h))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .flex_1()
                    .font(self.fonts.mono.clone())
                    .text_size(px(13.))
                    .child(list),
            )
            .when(
                c.accepts_input()
                    || self
                        .palette
                        .as_ref()
                        .is_some_and(|p| p.kind == Kind::RunInput),
                |s| s.child(self.console_input(c, cx)),
            )
    }
}

impl Violet {
    /// Reuse the input-method aware single-line field. It only takes
    /// focus on click or shortcut, and keeps focus between input lines.
    fn console_input(&self, c: &run::Console, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let active = self.palette.as_ref().filter(|p| p.kind == Kind::RunInput);
        let mut bar = row()
            .px_2()
            .h(px(35.))
            .gap_2()
            .flex_shrink_0()
            .text_size(px(12.))
            .text_color(rgb(t.muted))
            .border_t_1()
            .border_color(rgb(if active.is_some() { t.focus } else { t.line }))
            .child(icon(Icon::CornerDownLeft, 14.).text_color(rgb(t.link)));
        if let Some(p) = active {
            bar = bar
                .child(space().h(px(30.)).child(self.palette_field(p, 0, cx)))
                .when(!p.note.is_empty(), |s| {
                    s.child(
                        div()
                            .truncate()
                            .text_color(rgb(t.error))
                            .child(self.tr(&p.note).to_owned()),
                    )
                })
                .when(c.accepts_input(), |s| {
                    s.child(
                        row()
                            .id("send-line")
                            .h(px(25.))
                            .px_2()
                            .rounded(px(4.))
                            .bg(rgb(t.active))
                            .cursor_pointer()
                            .text_color(rgb(t.link))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(self.tr("Send"))
                            .on_click(cx.listener(|v, _, w, cx| {
                                if v.ime.is_none() {
                                    v.choose(false, w, cx);
                                }
                            })),
                    )
                })
                .child(
                    action("close-stdin-field", Icon::X, self.tr("Cancel"), t, false).on_click(
                        cx.listener(|v, _, _, cx| {
                            v.dismiss();
                            cx.notify();
                        }),
                    ),
                );
        } else {
            let hint = self.hint("run-input", "Enter a line for the running program");
            bar = bar.child(
                space()
                    .id("console-stdin")
                    .cursor_text()
                    .truncate()
                    .child(hint)
                    .hover(move |s| s.text_color(rgb(t.text)))
                    .on_click(cx.listener(|v, _, w, cx| v.command("run-input", w, cx))),
            );
        }
        if c.accepts_input() {
            bar = bar.child(self.text_tool("run-eof", "EOF", Icon::LogOut, false, cx));
        }
        bar
    }
}
