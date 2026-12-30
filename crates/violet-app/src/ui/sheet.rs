//! Sheet selection is independent of the file path. The original is
//! always read-only; show the copy action instead of a fake source toggle.
use super::*;
use crate::sheets::Mount;

impl Violet {
    pub(super) fn sheet_header(
        &self,
        mut head: Div,
        i: usize,
        m: &Mount,
        cx: &Context<Self>,
    ) -> Div {
        let t = self.theme;
        let count = m.names().len();
        let width = self.pane_width(i);
        let label = if m.reader().is_some() && m.index == 0 {
            self.tr(m.label())
        } else {
            m.label()
        }
        .to_owned();
        if self.active != i {
            return head.child(div().max_w(relative(0.55)).truncate().child(label));
        }
        if m.reader().is_some() {
            head = head.child(if width > 510. {
                self.text_tool(
                    "sheet-preview",
                    if m.index == 0 {
                        "Preview data"
                    } else {
                        "Overview"
                    },
                    Icon::Eye,
                    m.index == 0,
                    cx,
                )
            } else {
                self.tool("sheet-preview", Icon::Eye, m.index == 0, cx)
            });
        }
        if width > 680. && m.view.formulas > 0 {
            let tip = self
                .tr("Formula values are cached or shown as text. Nothing is recalculated.")
                .to_owned();
            head = head.child(
                div()
                    .id("formula-hint")
                    .px_1()
                    .text_color(rgb(t.focus))
                    .child(format!("fx  {}", m.view.formulas))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into()),
            );
        }
        if m.view.partial && width > 580. {
            head = head.child(
                div()
                    .text_color(rgb(t.warning))
                    .child(self.tr("Partial preview")),
            );
        }
        if count > 1 && width > 515. {
            head = head.child(self.tool("sheet-prev", Icon::ChevronLeft, false, cx));
        }
        let hint = format!(
            "{}\n{}",
            label,
            self.hint("sheet-list", "Sheets and arrays")
        );
        let compact = width
            < if self.chinese() { 660. } else { 760. }
                + if m.reader().is_some() { 100. } else { 0. };
        head = head.child(
            row()
                .id("sheet-picker")
                .max_w(px((width * 0.35).min(305.)))
                .min_w_0()
                .gap_1()
                .h(px(27.))
                .px_2()
                .rounded(px(4.))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(t.hover)))
                .text_color(rgb(t.link))
                .child(div().min_w_0().truncate().child(label))
                .when(count > 1 && width > 430., |s| {
                    s.child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(t.muted))
                            .child(format!("{} / {}", m.index + 1, count)),
                    )
                })
                .child(icon(Icon::ChevronDown, 14.))
                .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                .on_click(cx.listener(|v, _, w, cx| v.command("sheet-list", w, cx))),
        );
        if count > 1 && width > 515. {
            head = head.child(self.tool("sheet-next", Icon::ChevronRight, false, cx));
        }
        if m.busy() {
            return head.child("…");
        }
        if m.view.rows == 0 {
            return head.child(self.tr("The sheet is empty"));
        }
        let filter = if m.filtered() {
            "Clear filter"
        } else {
            "Filter by selected value"
        };
        if width > 312. {
            head = head.child(if compact {
                self.tool("sheet-filter", Icon::ListFilter, m.filtered(), cx)
            } else {
                self.text_tool("sheet-filter", filter, Icon::ListFilter, m.filtered(), cx)
            });
        }
        head.child(if width > 455. {
            self.text_tool(
                "sheet-copy",
                if self.panes[i].cell_anchor.is_some() {
                    "Selection to CSV"
                } else {
                    "Edit CSV copy"
                },
                Icon::FilePlus,
                false,
                cx,
            )
        } else {
            self.tool("sheet-copy", Icon::FilePlus, false, cx)
        })
    }
}
