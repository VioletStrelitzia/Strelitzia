//! Filename hits are ordinary open targets, never synthetic line numbers.
use super::*;
use crate::review::Selected;
use ws::review::SearchTarget;

impl Violet {
    pub(super) fn search_targets(&self, cx: &Context<Self>) -> Div {
        let r = &self.review;
        let t = self.theme;
        let show_counts = !r.query.needle.is_empty() && (r.ready || r.busy);
        let options = [
            (
                SearchTarget::Both,
                "All",
                "Search filenames and contents",
                None,
            ),
            (
                SearchTarget::Names,
                "File names",
                "Search filenames only",
                Some(r.names.len()),
            ),
            (
                SearchTarget::Contents,
                "Contents",
                "Search contents only",
                Some(r.hits.len()),
            ),
        ];
        let mut modes = row().h(px(28.)).px_1().gap_1().flex_shrink_0();
        for (i, (target, label, hint, count)) in options.into_iter().enumerate() {
            let selected = target == r.target;
            let count =
                count.filter(|_| show_counts && (r.target == SearchTarget::Both || selected));
            let title = self.tr(hint).to_owned();
            modes = modes.child(
                row()
                    .id(("search-in", i))
                    .h(px(24.))
                    .px(px(7.))
                    .gap_1()
                    .rounded(px(4.))
                    .text_size(px(12.))
                    .cursor_pointer()
                    .text_color(rgb(if selected { t.link } else { t.muted }))
                    .when(selected, |s| s.bg(rgb(t.active)))
                    .when(!selected, |s| {
                        s.hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text)))
                    })
                    .child(self.tr(label))
                    .when_some(count, |s, n| {
                        s.child(
                            div()
                                .text_size(px(11.))
                                .text_color(rgb(if selected { t.link } else { t.faint }))
                                .child(n.to_string()),
                        )
                    })
                    .tooltip(move |_, cx| cx.new(|_| Tip(title.clone(), t)).into())
                    .on_click(cx.listener(move |v, _, _, cx| v.choose_target(target, cx))),
            );
        }
        modes.child(space()).children(self.skipped_badge())
    }

    pub(super) fn skipped_badge(&self) -> Option<Stateful<Div>> {
        let n = self.review.skipped;
        if n == 0 {
            return None;
        }
        let t = self.theme;
        let tip = if self.chinese() {
            format!("有 {n} 项正文未检索，可能包含非文本、超限或不可读的内容。")
        } else {
            format!("Skipped {n} content items, including non-text, oversized or unreadable data.")
        };
        Some(
            row()
                .id("search-skipped")
                .gap_1()
                .px_1()
                .flex_shrink_0()
                .text_size(px(11.))
                .text_color(rgb(t.faint))
                .child(icon(Icon::Info, 13.))
                .child(n.to_string())
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into()),
        )
    }

    pub(super) fn name_result(&self, ix: usize, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let r = &self.review;
        let hit = r.names.get(ix)?;
        let t = self.theme;
        let path = &hit.path;
        let selected = r.selected() == Selected::Name(ix);
        let id = r.id;
        let virtual_tab = untitled(path) || compare::virtual_file(path) || log_view::is_log(path);
        let (parent, tip) = if virtual_tab {
            (self.tr("Open files").to_owned(), self.tab_title(path))
        } else {
            let relative = self.relative_title(path, false);
            let parent = relative
                .rsplit_once(" / ")
                .map(|(p, _)| p.to_owned())
                .or_else(|| path.parent().map(|p| self.root_label(p)))
                .unwrap_or_default();
            (parent, ws::display_path(path))
        };
        let hint = format!(
            "{}\n{tip}\n{}",
            self.tr("File name match"),
            self.tr("Enter opens · Alt+Enter opens to the side")
        );
        Some(
            row()
                .id(("filename-result", ix))
                .w(px((self.docks.frame.left - 13.).max(128.)))
                .gap_2()
                .px_1()
                .h(px(29.))
                .rounded(px(4.))
                .cursor_pointer()
                .when(selected, |s| s.bg(rgb(t.selected)))
                .when(!selected, |s| s.hover(move |s| s.bg(rgb(t.hover))))
                .child(icon(file_icon(path), 14.).text_color(rgb(t.link)))
                .child(
                    space()
                        .text_size(px(13.))
                        .overflow_hidden()
                        .child(review_panel::excerpt(&hit.preview, "", t.link)),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .max_w(relative(0.35))
                        .truncate()
                        .text_color(rgb(t.faint))
                        .child(parent),
                )
                .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                .on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                    if v.review.id == id {
                        v.jump_name(ix, e.modifiers().alt);
                        cx.notify();
                    }
                })),
        )
    }
}
