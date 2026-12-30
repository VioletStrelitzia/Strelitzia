//! Persistent, virtualized workspace results. Only visible labels are shaped.
use super::*;
use crate::review::Row;

fn excerpt(snippet: &ws::review::Snippet, prefix: &str, color: u32) -> Div {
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
    pub(super) fn palette_field(&self, p: &Palette, ix: usize, cx: &Context<Self>) -> AnyElement {
        let t = self.theme;
        let active = ix == p.field;
        let field = p.fields[ix].text();
        let (s, sel) = if active && let Some(m) = &self.ime {
            (m.rope.to_string(), m.selection)
        } else {
            (field.to_string(), p.sel[ix])
        };
        let focus = self.focus.clone();
        let entity = cx.entity();
        let fonts = self.fonts.clone();
        canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                let mut run = fonts.run(s.len(), Ink::Normal, true, false, t);
                run.font = fonts.mono.clone();
                let layout =
                    w.text_system()
                        .shape_line(SharedString::from(s), px(15.), &[run], None);
                let x = layout.x_for_index(sel.head);
                let origin =
                    bounds.origin - point((x - bounds.size.width + px(8.)).max(px(0.)), px(0.));
                if active {
                    let caret = Bounds::new(origin + point(x, px(4.)), size(px(1.5), px(22.)));
                    w.handle_input(&focus, ElementInputHandler::new(caret, entity), cx);
                }
                w.with_content_mask(Some(ContentMask { bounds }), |w| {
                    if active {
                        let r = sel.range();
                        let a = layout.x_for_index(r.start);
                        let b = layout.x_for_index(r.end);
                        let rect = Bounds::new(
                            origin + point(a, px(4.)),
                            size((b - a).max(px(1.5)), px(22.)),
                        );
                        if r.is_empty() {
                            w.paint_quad(fill(rect, rgb(t.accent)))
                        } else {
                            w.paint_quad(fill(rect, rgb(t.selected)))
                        }
                    }
                    let _ = layout.paint(origin, px(30.), TextAlign::Left, None, w, cx);
                });
            },
        )
        .size_full()
        .into_any_element()
    }

    fn review_field(&self, ix: usize, cx: &Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let q = &self.review.query;
        let label = [
            "Search text",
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
            div()
                .text_size(px(13.))
                .truncate()
                .child(value.to_owned())
                .into_any_element()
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
        let mut tools = row()
            .w_full()
            .gap_1()
            .flex_shrink_0()
            .child(self.tool("search-open", Icon::Files, r.query.only_open, cx))
            .child(self.tool("workspace-replace", Icon::ReplaceAll, replacing, cx))
            .child(space());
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
        tools = tools
            .child(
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
            )
            .child(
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
        let mut panel = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_1()
            .child(tools);
        if r.folder.is_some() || r.query.only_open {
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
                        .on_click(cx.listener(|v, _, _, cx| {
                            if v.review.applying {
                                return;
                            }
                            v.review.folder = None;
                            v.review.query.only_open = false;
                            v.focus_review(0, cx);
                            if v.review_mode() {
                                v.update_query(cx)
                            }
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
                panel = panel
                    .child(self.review_field(2, cx))
                    .child(self.review_field(3, cx))
            }
        }
        if replacing {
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
                        .child(format!("{} ({})", self.tr("Apply selected"), r.checked))
                        .when(can, |d| {
                            d.cursor_pointer()
                                .on_click(cx.listener(|v, _, _, cx| v.apply_review(cx)))
                        }),
                )
                .child(space())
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
            panel = panel.child(controls).child(
                div()
                    .px_1()
                    .text_size(px(11.))
                    .text_color(rgb(t.faint))
                    .child(self.tr("In buffers only · save manually")),
            );
        }
        let info = if r.busy {
            self.tr("Search…").to_owned()
        } else if r.applying {
            "…".into()
        } else if !r.note.is_empty() {
            self.tr(&r.note).chars().take(260).collect()
        } else if r.hits.is_empty() {
            self.tr("No results").to_owned()
        } else if self.chinese() {
            format!("{} 个结果 · {} 个文件", r.hits.len(), r.groups)
        } else {
            format!("{} results · {} files", r.hits.len(), r.groups)
        };
        panel = panel.child(
            div()
                .px_1()
                .text_color(rgb(t.muted))
                .text_size(px(12.))
                .max_h(px(58.))
                .overflow_hidden()
                .child(info),
        );
        let list = uniform_list(
            "review-results",
            r.rows.len(),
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
        let (ix, header) = match r.rows.get(row_id)? {
            Row::File(i) => (*i, true),
            Row::Hit(i) => (*i, false),
        };
        let hit = r.hits.get(ix)?;
        let loc = &hit.location;
        let path = &loc.source.path;
        let selected = !header && r.selected == ix;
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
            let label = self
                .roots
                .iter()
                .find_map(|p| path.strip_prefix(p).ok())
                .map_or_else(
                    || {
                        if untitled(path) {
                            filename(path)
                        } else {
                            ws::display_path(path)
                        }
                    },
                    |p| p.to_string_lossy().into_owned(),
                );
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
