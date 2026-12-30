//! The welcome surface works without a workspace. Keep each recent row
//! bound to its path so a history reorder cannot remove the wrong entry.
use super::*;
use frame::mark;

impl Violet {
    pub(super) fn home(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let bounds = self.docks.frame;
        let recent = !self.navigation.recent_roots.is_empty();
        let wide = recent && bounds.center >= 846.;
        let compact = bounds.height < 550.;
        let width = (bounds.center - 52.).clamp(250., if wide { 890. } else { 464. });
        let mut actions = div()
            .flex()
            .flex_col()
            .min_w_0()
            .when(wide, |s| s.w(px(width * 0.435)))
            .when(!wide, |s| s.w_full());
        for (id, label) in [
            ("scratch", "New blank document"),
            ("open", "Open file"),
            ("folder", "Open folder"),
            ("ssh", "Connect via SSH"),
            ("examples", "Open an example"),
            ("search", "Search workspace"),
            ("commands", "Browse commands"),
        ] {
            let label = if id == "folder" && !self.roots.is_empty() {
                "Add folder"
            } else {
                label
            };
            let Some(meta) = commands::spec(id) else {
                continue;
            };
            if id == "examples" {
                actions = actions.child(
                    div()
                        .mx_2()
                        .my(px(if compact { 5. } else { 10. }))
                        .h(px(1.))
                        .bg(rgb(t.line)),
                );
            }
            actions = actions.child(
                row()
                    .id(id)
                    .w_full()
                    .h(px(if compact { 32. } else { 39. }))
                    .rounded(px(5.))
                    .px_2()
                    .gap_3()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)).text_color(rgb(t.text)))
                    .child(icon(meta.icon, 16.).text_color(rgb(t.link)))
                    .child(space().truncate().child(self.tr(label)))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .text_color(rgb(t.faint))
                            .child(self.keys_label(id)),
                    )
                    .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx))),
            );
        }
        let body = div()
            .flex()
            .when(!wide, |d| d.flex_col())
            .w_full()
            .gap(px(if wide { 52. } else { 18. }))
            .child(actions)
            .when(recent, |s| s.child(self.recent_list(wide, compact, cx)));
        let page = div()
            .flex()
            .flex_col()
            .w(px(width))
            .mx_auto()
            .flex_shrink_0()
            .py(px(if compact { 14. } else { 40. }))
            .text_color(rgb(t.muted))
            .child(
                row()
                    .gap_3()
                    .mb(px(if compact { 12. } else { 26. }))
                    .child(mark(if compact { 35. } else { 50. }))
                    .child(
                        div()
                            .font_family(self.fonts.serif.family.clone())
                            .text_color(rgb(t.text))
                            .text_size(px(if compact { 28. } else { 36. }))
                            .line_height(px(if compact { 40. } else { 52. }))
                            .child("Strelitzia"),
                    ),
            )
            .child(body);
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
                        .child(page),
                ),
        )
    }

    fn recent_list(&self, wide: bool, compact: bool, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut list = div()
            .flex()
            .flex_col()
            .min_w_0()
            .when(wide, |s| s.flex_1())
            .when(!wide, |s| {
                s.w_full().pt_2().border_t_1().border_color(rgb(t.line))
            })
            .child(
                row()
                    .h(px(32.))
                    .px_2()
                    .text_size(px(13.))
                    .gap_2()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .child(self.tr("Recent workspaces")),
                    )
                    .child(space())
                    .child(self.text_tool("workspaces", "View all", Icon::History, false, cx)),
            );
        for (i, path) in self
            .navigation
            .recent_roots
            .iter()
            .take(4)
            .cloned()
            .enumerate()
        {
            let remove = path.clone();
            let tip = path.display().to_string();
            let parent = self.parent_label(&path, if wide { 42 } else { 50 });
            list = list.child(
                row()
                    .id(("recent", i))
                    .px_2()
                    .gap_2()
                    .h(px(if compact { 45. } else { 52. }))
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(
                        icon(
                            if self.roots.contains(&path) {
                                Icon::FolderOpen
                            } else {
                                Icon::Folder
                            },
                            16.,
                        )
                        .text_color(rgb(t.faint)),
                    )
                    .child(
                        space()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_color(rgb(t.text))
                                    .child(filename(&path)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .truncate()
                                    .text_color(rgb(t.faint))
                                    .child(parent),
                            ),
                    )
                    .child(
                        action("forget-folder", Icon::X, self.tr("Forget folder"), t, false)
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.navigation.recent_roots.retain(|p| p != &remove);
                                if v.navigation.save_recent().is_err() {
                                    v.message = "Could not write recent folders".into()
                                }
                                cx.notify()
                            })),
                    )
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.open_recent_workspace(path.clone());
                        cx.notify()
                    })),
            );
        }
        list
    }
}
