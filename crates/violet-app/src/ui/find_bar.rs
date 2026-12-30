//! Search stays actionable after choosing a result. Mount at the bottom so
//! dismissing a hit cannot move the start of a drag selection.
use super::*;

impl Violet {
    pub(crate) fn switch_find_mode(&mut self, replace: bool, cx: &mut Context<Self>) {
        if replace && !self.writable() {
            return;
        }
        if replace && self.data_mode() {
            self.open_dialog(Dialog::SourceReplace);
        } else if let Some(p) = self.palette.as_mut().filter(|p| p.kind.is_find()) {
            self.ime = None;
            p.kind = if replace { Kind::Replace } else { Kind::Find };
            p.field = usize::from(replace && p.fields[0].text().len_bytes() > 0);
            p.sel[p.field] = Selection {
                anchor: 0,
                head: p.fields[p.field].text().len_bytes(),
            };
        }
        cx.notify();
    }

    pub(super) fn find_tabs(&self, p: &Palette, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut bar = row().px_1().gap_1().h(px(35.)).text_size(px(12.));
        for (id, label, replace) in [
            ("find", "Find", false),
            (
                "replace",
                if self.data_mode() {
                    "Replace in source"
                } else {
                    "Replace"
                },
                true,
            ),
        ] {
            if replace && !self.writable() {
                continue;
            }
            let active = replace == (p.kind == Kind::Replace);
            let tip = self.hint(id, label);
            bar = bar.child(
                row()
                    .id(("find-tab", replace as usize))
                    .h(px(26.))
                    .px_2()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_color(rgb(if active { t.link } else { t.muted }))
                    .when(active, |s| s.bg(rgb(t.active)))
                    .when(!active, |s| s.hover(move |d| d.bg(rgb(t.hover))))
                    .child(self.tr(label))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
                    .on_click(cx.listener(move |v, _, _, cx| v.switch_find_mode(replace, cx))),
            );
        }
        bar = bar.child(space());
        if self.result_count() > 0 {
            bar = bar
                .child(self.tool("find-previous", Icon::ChevronUp, false, cx))
                .child(self.tool("find-next", Icon::ChevronDown, false, cx));
        }
        bar
    }

    pub(super) fn find_strip(&self, i: usize, cx: &Context<Self>) -> Option<Div> {
        let (ix, n) = self.match_number(i)?;
        let t = self.theme;
        let project = self.review_position().is_some();
        let needle = if project {
            &self.review.query.needle
        } else {
            &self.find.query
        };
        let label = if project {
            self.tr("Search results")
        } else {
            self.tr("Find in document")
        };
        let hint = if project {
            label.to_owned()
        } else {
            self.hint("find", "Find in document")
        };
        let count = if !project && n > violet_core::find::LIMIT {
            format!("{} / 10,000+", ix + 1)
        } else {
            format!("{} / {n}", ix + 1)
        };
        let needle = needle
            .chars()
            .take(180)
            .collect::<String>()
            .replace(['\r', '\n'], " ");
        Some(
            row()
                .h(px(32.))
                .flex_shrink_0()
                .px_2()
                .gap_1()
                .border_t_1()
                .border_color(rgb(t.line))
                .bg(rgb(t.panel))
                .text_size(px(12.))
                .text_color(rgb(t.muted))
                .child(
                    row()
                        .id("return-to-search")
                        .min_w_0()
                        .flex_1()
                        .gap_2()
                        .h_full()
                        .cursor_pointer()
                        .hover(move |s| s.text_color(rgb(t.link)))
                        .child(icon(if project { Icon::Files } else { Icon::Search }, 14.))
                        .when(self.pane_width(i) > 490. || needle.is_empty(), |s| {
                            s.child(self.tr(if project { "Search results" } else { "Find" }))
                        })
                        .child(space().truncate().child(needle))
                        .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                        .on_click(cx.listener(move |v, _, w, cx| {
                            if project {
                                v.docks.show(Side::Review);
                                if v.review.navigation.is_none() {
                                    v.focus_review(0, cx);
                                }
                                cx.notify();
                            } else {
                                v.command("find", w, cx)
                            }
                        })),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .px_1()
                        .text_color(rgb(t.link))
                        .child(count),
                )
                .child(self.tool("find-previous", Icon::ChevronUp, false, cx))
                .child(self.tool("find-next", Icon::ChevronDown, false, cx))
                .child(
                    action("close-result", Icon::X, self.tr("Dismiss match"), t, false).on_click(
                        cx.listener(move |v, _, _, cx| {
                            if v.match_number(i).is_some() {
                                v.clear_match();
                                cx.notify();
                            }
                        }),
                    ),
                ),
        )
    }
    pub(crate) fn clear_match(&mut self) {
        let pane = self.pane_mut();
        if let Some(hit) = pane.highlight.take()
            && pane.sel.len() == 1
            && pane.sel[0].range() == hit
        {
            pane.sel[0] = Selection::at(hit.start);
        }
        self.review.followed = None;
    }
}
