//! Persistent, virtualized workspace results. Only visible labels are shaped.
use super::*;
use crate::review::{Row, Selected};

pub(super) fn excerpt(snippet: &ws::review::Snippet, prefix: &str, color: u32) -> Div {
    let mut text = gpui::StyledText::new(format!("{prefix}{}", snippet.text));
    if !snippet.focus.is_empty() {
        let span = prefix.len() + snippet.focus.start..prefix.len() + snippet.focus.end;
        text = text.with_highlights([(
            span,
            gpui::HighlightStyle {
                color: Some(rgb(color).into()),
                font_weight: Some(FontWeight::BOLD),
                background_color: Some(rgba((color << 8) | 0x22).into()),
                ..Default::default()
            },
        )]);
    }
    div().truncate().child(text)
}
impl Violet {
    pub(super) fn compact_search(&self) -> bool {
        self.docks.side == Side::Review && self.docks.frame.height < 440.
    }
    fn review_field(&self, ix: usize, cx: &Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let q = &self.review.query;
        let label = [
            if q.replacement.is_some() || self.review.navigation.is_some() {
                "Search text"
            } else {
                "Search"
            },
            "Replacement",
            "Files to include",
            "Files to exclude",
        ][ix];
        let value = [
            q.needle.as_str(),
            q.replacement.as_deref().unwrap_or_default(),
            &q.include,
            &q.exclude,
        ][ix];
        let p = self.palette.as_ref().filter(|p| p.kind.review());
        let active = p.is_some_and(|p| p.field == ix);
        let input = if let Some(p) = p {
            self.palette_field(p, ix, cx)
        } else {
            self.review_label(value, ix, cx)
        };
        row()
            .id(("review-field", ix))
            .flex_shrink_0()
            .h(px(32.))
            .w_full()
            .gap_2()
            .px_2()
            .bg(rgb(t.paper))
            .border_1()
            .border_color(rgb(if active { t.focus } else { t.line }))
            .rounded(px(5.))
            .cursor_text()
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(t.muted))
                    .child(self.tr(label)),
            )
            .child(
                space()
                    .h(px(30.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .overflow_hidden()
                    .child(input),
            )
            .on_click(cx.listener(move |v, _, _, cx| v.focus_review(ix, cx)))
    }
    // hygiene: allow-long(reason="Compose search, replacement selection and the virtualized result list in one focus order.")
    pub(super) fn review_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let r = &self.review;
        let replacing = r.query.replacement.is_some();
        let normal = r.navigation.is_none();
        let only_open = r.query.only_open;
        let compact = self.compact_search();
        let mut tools = row()
            .w_full()
            .gap(px(if compact { 2. } else { 4. }))
            .h(px(if compact { 32. } else { 36. }))
            .flex_shrink_0();
        for (id, label, on) in [
            ("search", "Find", false),
            ("workspace-replace", "Replace", true),
        ] {
            let selected = normal && replacing == on;
            let hint = self.hint(id, label);
            tools = tools.child(
                row()
                    .id(("review-mode", u32::from(on)))
                    .h(px(26.))
                    .px_2()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .text_color(rgb(if selected { t.link } else { t.muted }))
                    .when(selected, |s| s.bg(rgb(t.active)))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(self.tr(label))
                    .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if selected {
                            v.focus_review(0, cx)
                        } else {
                            v.change_search(on, only_open, cx)
                        }
                    })),
            );
        }
        tools = tools.child(space());
        if normal {
            for (id, i, label, enabled) in [
                ("c", Icon::CaseSensitive, "Match case", r.query.exact_case),
                ("w", Icon::WholeWord, "Whole word", r.query.word),
                ("r", Icon::Regex, "Regular expression", r.query.regex),
            ] {
                tools = tools.child(
                    action(
                        id,
                        i,
                        &format!("{}  ·  Alt+{}", self.tr(label), id.to_uppercase()),
                        t,
                        enabled,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| v.toggle_review(id, cx))),
                );
            }
            tools = tools.child(
                action(
                    "globs",
                    Icon::ListFilter,
                    self.tr("File filters"),
                    t,
                    r.show_filters || !r.query.include.is_empty() || !r.query.exclude.is_empty(),
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.review.show_filters ^= true;
                    v.focus_review(if v.review.show_filters { 2 } else { 0 }, cx);
                    cx.notify();
                })),
            );
        }
        tools = tools.child(
            action(
                "refresh-results",
                Icon::RefreshCw,
                self.tr("Refresh results"),
                t,
                false,
            )
            .on_click(cx.listener(|v, _, _, cx| {
                if let Some(req) = v.review.navigation.clone() {
                    if matches!(req, navigation::Request::Language) {
                        if !v.panes.is_empty() {
                            v.language_definition(cx)
                        }
                    } else {
                        v.navigate_notes(req, cx)
                    }
                    return;
                }
                v.focus_review(0, cx);
                if v.review_mode() {
                    v.update_query(cx)
                }
            })),
        );
        if compact {
            tools = tools.child(self.tool("sidebar", Icon::X, false, cx))
        }
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(if compact { 2. } else { 4. }))
            .child(tools);
        if normal && r.folder.is_none() {
            let scope = [("Workspace", false), ("Open files", true)]
                .into_iter()
                .map(|(label, open)| {
                    let current = only_open == open;
                    let id = if open { "search-open" } else { "search" };
                    let hint = self.hint(id, commands::spec(id).unwrap().label);
                    row()
                        .id(("scope", u32::from(open)))
                        .gap_1()
                        .px_2()
                        .h(px(25.))
                        .rounded(px(4.))
                        .cursor_pointer()
                        .text_color(rgb(if current { t.text } else { t.faint }))
                        .text_size(px(12.))
                        .when(current, |s| s.bg(rgb(t.raised)))
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .child(icon(if open { Icon::Files } else { Icon::Folder }, 13.))
                        .child(self.tr(label))
                        .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if !current {
                                v.change_search(replacing, open, cx)
                            } else {
                                v.focus_review(0, cx)
                            }
                        }))
                });
            panel = panel.child(row().gap_1().flex_shrink_0().children(scope));
        }
        if normal && r.folder.is_some() {
            let (scope, label) = r.folder.as_deref().map_or_else(
                || (Icon::Files, self.tr("Search open files").to_owned()),
                |p| (Icon::Folder, ws::display_path(p)),
            );
            panel = panel.child(
                row()
                    .gap_1()
                    .text_color(rgb(t.muted))
                    .text_size(px(12.))
                    .child(icon(scope, 14.))
                    .child(space().truncate().child(label))
                    .child(
                        action(
                            "clear-scope",
                            Icon::X,
                            self.tr("Search workspace"),
                            t,
                            false,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if v.review.applying {
                                return;
                            }
                            v.review.folder = None;
                            v.change_search(replacing, false, cx)
                        })),
                    ),
            );
        }
        if let Some(req) = &r.navigation {
            panel = panel.child(
                div()
                    .px_1()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.tr(req.label())),
            );
        }
        if r.navigation.is_none()
            || matches!(r.navigation, Some(navigation::Request::Symbols(_, false)))
        {
            panel = panel.child(self.review_field(0, cx));
            if replacing {
                panel = panel.child(self.review_field(1, cx))
            }
            if r.show_filters {
                if compact {
                    panel = panel.child(
                        row()
                            .gap_1()
                            .flex_shrink_0()
                            .children([2, 3].map(|n| space().child(self.review_field(n, cx)))),
                    )
                } else {
                    panel = panel
                        .child(self.review_field(2, cx))
                        .child(self.review_field(3, cx))
                }
            }
        }
        if replacing {
            let deleting = r.query.replacement.as_ref().is_some_and(String::is_empty) && normal;
            let can = r.can_apply();
            let controls = row()
                .flex_shrink_0()
                .gap_2()
                .px_1()
                .text_size(px(12.))
                .child(
                    row()
                        .id("apply-review")
                        .gap_1()
                        .rounded(px(4.))
                        .px_2()
                        .h(px(27.))
                        .bg(rgb(if can { t.active } else { t.raised }))
                        .text_color(rgb(if can { t.link } else { t.faint }))
                        .child(icon(Icon::Check, 14.))
                        .child(format!(
                            "{} ({})",
                            self.tr(if compact && deleting {
                                "Remove matches"
                            } else {
                                "Apply selected"
                            }),
                            r.checked
                        ))
                        .when(can, |d| {
                            d.cursor_pointer()
                                .on_click(cx.listener(|v, _, _, cx| v.apply_review(cx)))
                        }),
                )
                .child(space().truncate().when(compact, |s| {
                    s.text_size(px(11.))
                        .text_color(rgb(t.faint))
                        .child(self.tr("Save manually"))
                }))
                .child(
                    row()
                        .id("select-review")
                        .cursor_pointer()
                        .text_color(rgb(t.muted))
                        .child(self.tr(if r.checked == 0 {
                            "Select all"
                        } else {
                            "Deselect all"
                        }))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.review.toggle(None, false);
                            cx.notify()
                        })),
                );
            panel = panel.child(controls).when(!compact, |s| {
                s.child(
                    div()
                        .px_1()
                        .text_size(px(11.))
                        .text_color(rgb(t.faint))
                        .child(self.tr(if deleting {
                            "Empty replacement removes matches · save manually"
                        } else {
                            "Replace contents only · save manually"
                        })),
                )
            });
        }
        if normal && self.roots.is_empty() && !only_open && (!compact || self.tabs.is_empty()) {
            panel = panel.child(
                row()
                    .gap_1()
                    .pl_1()
                    .text_size(px(12.))
                    .text_color(rgb(t.faint))
                    .child(space().truncate().child(self.tr(if self.tabs.is_empty() {
                        "No folder open"
                    } else {
                        "Searching open tabs only"
                    })))
                    .child(self.text_tool("folder", "Open folder", Icon::FolderOpen, true, cx)),
            );
        }
        if normal && !replacing {
            panel = panel.child(self.search_targets(cx));
        }
        let info = if r.busy {
            self.tr("Search…").to_owned()
        } else if r.applying {
            "…".into()
        } else if !r.note.is_empty() {
            self.tr(&r.note).chars().take(260).collect()
        } else if normal && only_open && self.tabs.is_empty() {
            self.tr("No files open").to_owned()
        } else if normal && r.query.needle.is_empty() {
            self.tr("Type to search").to_owned()
        } else if r.hits.is_empty() && r.names.is_empty() {
            self.tr(if normal && replacing {
                "No content matches. File names are unchanged."
            } else {
                "No results"
            })
            .to_owned()
        } else if normal && !replacing {
            String::new()
        } else if self.chinese() {
            format!("{} 个结果 · {} 个文件", r.hits.len(), r.groups)
        } else {
            format!("{} results · {} files", r.hits.len(), r.groups)
        };
        panel = panel.when(!info.is_empty(), |s| {
            s.child(
                row()
                    .gap_1()
                    .child(
                        space()
                            .px_1()
                            .text_color(rgb(t.muted))
                            .text_size(px(12.))
                            .max_h(px(58.))
                            .overflow_hidden()
                            .child(info),
                    )
                    .when(normal && replacing, |s| s.children(self.skipped_badge())),
            )
        });
        let list = uniform_list(
            "review-results",
            r.names.len() + r.rows.len(),
            cx.processor(move |v, range: Range<usize>, _, cx| {
                range
                    .filter_map(|row_id| v.review_row(row_id, cx))
                    .collect()
            }),
        )
        .track_scroll(&r.scroll)
        .flex_1()
        .min_h_0();
        panel.child(list)
    }

    fn review_row(&self, row_id: usize, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let r = &self.review;
        let t = self.theme;
        let replacing = r.query.replacement.is_some();
        if row_id < r.names.len() {
            return self.name_result(row_id, cx);
        }
        let (ix, header) = match r.rows.get(row_id - r.names.len())? {
            Row::File(i) => (*i, true),
            Row::Hit(i) => (*i, false),
        };
        let hit = r.hits.get(ix)?;
        let loc = &hit.location;
        let path = &loc.source.path;
        let selected = !header && r.selected() == Selected::Text(ix);
        let mut item = row()
            .id(("result", row_id))
            .w(px((self.docks.frame.left - 13.).max(128.)))
            .gap_1()
            .px_1()
            .h(px(if replacing { 46. } else { 29. }))
            .rounded(px(4.))
            .overflow_hidden()
            .when(header, |d| d.bg(rgb(t.raised)))
            .when(selected, |d| d.bg(rgb(t.selected)))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(t.hover)));
        if replacing {
            let (on, enabled, mixed) = if header {
                let (mut on, mut enabled, mut off) = (false, false, false);
                for h in r.hits[ix..]
                    .iter()
                    .take_while(|h| h.location.source.path == *path)
                {
                    on |= h.checked;
                    enabled |= h.replacement.is_some();
                    off |= !h.checked && h.replacement.is_some();
                }
                (on, enabled, on && off)
            } else {
                (hit.checked, hit.replacement.is_some(), false)
            };
            item = item.child(
                row()
                    .id(("check-hit", row_id))
                    .w(px(22.))
                    .h_full()
                    .justify_center()
                    .text_color(rgb(if on { t.link } else { t.faint }))
                    .child(icon(
                        if !enabled {
                            Icon::Lock
                        } else if mixed {
                            Icon::SquareMinus
                        } else if on {
                            Icon::SquareCheck
                        } else {
                            Icon::Square
                        },
                        15.,
                    ))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        cx.stop_propagation();
                        v.review.toggle(Some(ix), header);
                        cx.notify()
                    })),
            );
        }
        if header {
            let label = self.relative_title(path, false);
            let tip = if untitled(path) {
                label.clone()
            } else {
                ws::display_path(path)
            };
            item = item.tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into());
            item = item.child(icon(file_icon(path), 14.)).child(
                space()
                    .truncate()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            );
        } else {
            let mut preview = space()
                .flex()
                .flex_col()
                .overflow_hidden()
                .text_size(px(12.))
                .line_height(px(19.))
                .child(if hit.changed.is_some() {
                    excerpt(&hit.preview, "− ", t.error)
                } else {
                    excerpt(&hit.preview, "", t.link)
                });
            if let Some(next) = &hit.changed {
                preview = preview.child(excerpt(next, "+ ", t.success));
            }
            item = item
                .child(
                    div()
                        .min_w(px(38.))
                        .text_size(px(11.))
                        .text_color(rgb(t.faint))
                        .child(format!("{}:{}", loc.line, loc.column)),
                )
                .child(preview);
        }
        Some(
            item.on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                v.jump_review(ix, e.modifiers().alt);
                cx.notify()
            })),
        )
    }
}
