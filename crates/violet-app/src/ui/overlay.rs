//! Transient overlays share keyboard state with the command palette.
use super::*;
impl Violet {
    fn file_menu(&self, menu: &Menu, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let items = self.menu_items(menu);
        let size = w.viewport_size();
        let x = menu.position.x.min(size.width - px(206.)).max(px(4.));
        let y = menu
            .position
            .y
            .min(size.height - px(16. + 30. * items.len() as f32))
            .max(px(4.));
        let panel = div()
            .absolute()
            .left(x)
            .top(y)
            .w(px(200.))
            .p_1()
            .rounded(px(7.))
            .shadow_lg()
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.raised))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(items.iter().copied().enumerate().map(|(i, item)| {
                let (label, symbol) = match item {
                    Item::Open => ("Open", Icon::File),
                    Item::Split => ("Open to the side", Icon::Columns2),
                    Item::NewFile => ("New file…", Icon::FilePlus),
                    Item::NewFolder => ("New folder…", Icon::FolderPlus),
                    Item::Search => ("Find in folder…", Icon::Search),
                    Item::Rename => ("Rename…", Icon::PencilLine),
                    Item::Duplicate => ("Duplicate…", Icon::CopyPlus),
                    Item::Copy => ("Copy path", Icon::Copy),
                    Item::Refresh => ("Refresh", Icon::RefreshCw),
                    Item::Pause => ("Pause folder", Icon::Pause),
                    Item::Resume => ("Resume folder", Icon::Play),
                    Item::Remove => ("Remove from workspace", Icon::FolderMinus),
                    Item::Delete => ("Delete…", Icon::Trash2),
                };
                row()
                    .id(("file-action", i))
                    .h(px(30.))
                    .px_2()
                    .gap_2()
                    .text_size(px(13.))
                    .rounded(px(4.))
                    .text_color(rgb(if item == Item::Delete {
                        t.error
                    } else {
                        t.text
                    }))
                    .cursor_pointer()
                    .when(menu.selected == Some(i), |d| d.bg(rgb(t.active)))
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .child(icon(symbol, 14.))
                    .child(self.tr(label))
                    .on_click(cx.listener(move |v, _, _, cx| v.choose_tree_item(item, cx)))
            }));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.tree_menu = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, _, cx| {
                    v.tree_menu = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(panel)
    }
    // hygiene: allow-long(reason="Modal precedence, layering and focus belong to the same GPUI overlay tree.")
    pub(super) fn overlay(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let t = self.theme;
        let width = f32::from(w.viewport_size().width);
        let height = f32::from(w.viewport_size().height);
        let wrap = self
            .input_surface(div(), cx)
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px((height * 0.1).min(76.)))
            .bg(rgba(0x00000033));
        let panel = div()
            .flex()
            .flex_col()
            .w(px((width - 50.).clamp(280., 640.)))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.paper))
            .shadow_lg()
            .overflow_hidden();
        if let Some(request) = &self.remote.attempt {
            return Some(self.login_overlay(request, w, cx));
        }
        if let Some(dialog) = &self.dialog {
            return Some(self.question(dialog, w, cx));
        }
        if let Some(menu) = &self.popup {
            return Some(self.menu_overlay(menu, w, cx));
        }
        if let Some(menu) = &self.tree_menu {
            return Some(self.file_menu(menu, w, cx));
        }
        if let Some(selected) = self.settings.row {
            return Some(self.preferences(selected, height, cx));
        }
        let p = self.palette.as_ref()?;
        if p.kind == Kind::Connect {
            return Some(self.ssh_form(p, w, cx));
        }
        if p.kind.review()
            || (p.kind == Kind::RunInput
                && !self.zen
                && self.console.as_ref().is_some_and(|c| c.expanded))
        {
            return None;
        }
        if p.message.is_some() {
            return Some(
                wrap.on_drop(cx.listener(Self::drop_paths))
                    .child(self.message_input(width, height, cx)),
            );
        }
        if let Kind::Value(edit) = p.kind {
            return Some(self.value_panel(p, edit, width, cx));
        }
        if let Some(prompt) = self.short_prompt(p, width, cx) {
            return Some(prompt);
        }
        let mut body = panel.p_1();
        if p.kind.switchable() {
            body = body.child(self.picker_tabs(p, cx));
        }
        if p.kind.is_find() {
            body = body.child(self.find_tabs(p, cx));
        }
        for ix in 0..if p.kind == Kind::Replace { 2 } else { 1 } {
            let input = self.palette_field(p, ix, cx);
            let mut field = row()
                .id(("input", ix))
                .h(px(40.))
                .px_2()
                .gap_2()
                .border_b_1()
                .border_color(rgb(t.line))
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.ime = None;
                    if let Some(p) = &mut v.palette {
                        p.field = ix;
                    }
                    cx.notify()
                }))
                .child(
                    icon(
                        if ix == 0 {
                            Icon::Search
                        } else {
                            Icon::ReplaceAll
                        },
                        16.,
                    )
                    .text_color(rgb(t.link)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(t.faint))
                        .child(
                            self.tr(if p.kind.switchable() || p.kind.is_find() && ix == 0 {
                                "Search"
                            } else if ix == 1 {
                                "With"
                            } else if p.kind == Kind::Quick
                                && p.fields[0].text().chars().next() == Some('>')
                            {
                                "Command"
                            } else {
                                p.kind.title()
                            }),
                        ),
                )
                .child(space().h(px(30.)).child(input));
            if ix == 0 {
                if p.kind.is_find() {
                    for (id, icon, label, enabled) in [
                        (
                            "case",
                            Icon::CaseSensitive,
                            "Match case",
                            !self.find.options.ignore_case,
                        ),
                        (
                            "word",
                            Icon::WholeWord,
                            "Whole word",
                            self.find.options.whole_word,
                        ),
                    ] {
                        field = field.child(action(id, icon, self.tr(label), t, enabled).on_click(
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.toggle_find_option(id, cx);
                            }),
                        ));
                    }
                }
                field = field
                    .child(
                        div()
                            .text_color(rgb(t.faint))
                            .text_size(px(12.))
                            .child(if p.busy {
                                "…".into()
                            } else if p.kind.is_find() && self.search_is_stale() {
                                self.tr("Document changed · search again").into()
                            } else if !p.note.is_empty() {
                                self.tr(&p.note).to_owned()
                            } else if matches!(p.kind, Kind::Entry(_))
                                || (p.kind.switchable() && p.items.is_empty())
                                || (p.kind.is_find() && self.find.query.is_empty())
                            {
                                String::new()
                            } else {
                                let count = self.result_count();
                                if p.kind.is_find() && count > 0 {
                                    format!("{} / {count}", p.index + 1)
                                } else {
                                    count.to_string()
                                }
                            }),
                    )
                    .child(
                        action("dismiss", Icon::X, self.tr("Close"), t, false).on_click(
                            cx.listener(|v, _, _, cx| {
                                v.dismiss();
                                cx.notify();
                            }),
                        ),
                    );
            } else {
                for (name, all) in [("Replace", false), ("Replace all", true)] {
                    field = field.child(
                        row()
                            .id(name)
                            .h(px(26.))
                            .px_2()
                            .rounded(px(4.))
                            .bg(rgb(t.raised))
                            .text_size(px(12.))
                            .cursor_pointer()
                            .child(self.tr(name))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.replace_matches(all, cx)
                            })),
                    );
                }
            }
            body = body.child(field);
        }
        let count = self.result_count();
        if count > 0 {
            let list = uniform_list(
                "query-results",
                count,
                cx.processor(move |v, range: Range<usize>, _, cx| {
                    let Some(p) = v.palette.as_ref() else {
                        return vec![];
                    };
                    range
                        .filter_map(|ix| {
                            let mut highlight = None;
                            let (sym, left, right) = if p.kind.is_find() {
                                let (snippet, line, column) = v.match_preview(ix)?;
                                highlight = Some(review_panel::excerpt(&snippet, "", t.link));
                                (
                                    Icon::CornerDownLeft,
                                    String::new(),
                                    format!("{line}:{column}"),
                                )
                            } else if let Kind::Events(version) = p.kind {
                                let index = *p.events.get(ix)? as usize;
                                let label = v.event_label(version, index)?;
                                (Icon::MessagesSquare, label, format!("#{}", index + 1))
                            } else {
                                match p.items.get(ix)? {
                                    Choice::Chapter { unit, label, .. } => (
                                        Icon::BookOpen,
                                        label.clone(),
                                        format!("{} {}", v.tr("Chapter"), unit + 1),
                                    ),
                                    Choice::Sheet(i) => {
                                        let m = v.sheet()?;
                                        (
                                            if m.index == *i {
                                                Icon::Check
                                            } else {
                                                Icon::Table2
                                            },
                                            m.names().get(*i)?.clone(),
                                            format!("{} / {}", i + 1, m.names().len()),
                                        )
                                    }
                                    Choice::Example(i) => {
                                        let example = examples::EXAMPLES.get(*i)?;
                                        (
                                            file_icon(Path::new(example.name)),
                                            v.tr(example.title).to_owned(),
                                            example.name.into(),
                                        )
                                    }
                                    Choice::Schema(id, label) => {
                                        (Icon::Route, label.clone(), id.clone())
                                    }
                                    Choice::Command(id, label) => (
                                        commands::spec(id).unwrap().icon,
                                        v.tr(label).to_owned(),
                                        v.keys_label(id),
                                    ),
                                    Choice::Open(hit) if matches!(p.kind, Kind::TraceDiff(..)) => (
                                        Icon::Columns2,
                                        hit.label.clone(),
                                        format!("#{} / #{}", hit.line, hit.score),
                                    ),
                                    Choice::Open(hit)
                                        if matches!(p.kind, Kind::PdfFind | Kind::PdfOutline) =>
                                    {
                                        (
                                            Icon::FileText,
                                            hit.label.clone(),
                                            format!("{} {}", v.tr("Page"), hit.line),
                                        )
                                    }
                                    Choice::Open(hit) if p.kind == Kind::Workspaces => (
                                        Icon::Folder,
                                        filename(&hit.path),
                                        v.parent_label(&hit.path, 24),
                                    ),
                                    Choice::Open(hit) => (
                                        file_icon(&hit.path),
                                        if p.kind == Kind::Quick && untitled(&hit.path) {
                                            v.tab_title(&hit.path)
                                        } else {
                                            hit.label.clone()
                                        },
                                        if matches!(p.kind, Kind::Complete(_)) {
                                            v.tr("Current file").to_owned()
                                        } else if p.kind == Kind::Quick && untitled(&hit.path) {
                                            v.tr("Open files").to_owned()
                                        } else if p.kind != Kind::Quick {
                                            format!("{}:{}", filename(&hit.path), hit.line)
                                        } else {
                                            v.parent_label(&hit.path, 24)
                                        },
                                    ),
                                }
                            };
                            Some(
                                row()
                                    .id(("match", ix))
                                    .h(px(34.))
                                    .w_full()
                                    .px_2()
                                    .gap_2()
                                    .rounded(px(5.))
                                    .cursor_pointer()
                                    .when(ix == p.index, |d| d.bg(rgb(t.active)))
                                    .when(ix != p.index, |d| d.hover(move |d| d.bg(rgb(t.hover))))
                                    .child(icon(sym, 14.).text_color(rgb(t.faint)))
                                    .child(space().truncate().child(
                                        highlight.unwrap_or_else(|| div().truncate().child(left)),
                                    ))
                                    .child(
                                        div()
                                            .max_w(px(190.))
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(rgb(t.faint))
                                            .child(right),
                                    )
                                    .on_click(cx.listener(
                                        move |v, e: &gpui::ClickEvent, w, cx| {
                                            let split = e.modifiers().alt;
                                            if let Some(p) = &mut v.palette {
                                                p.index = ix;
                                                v.choose(split, w, cx)
                                            }
                                        },
                                    )),
                            )
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.query_scroll)
            .h(px((count as f32 * 34.)
                .min(
                    (height
                        - if p.kind == Kind::Replace {
                            220.
                        } else if p.kind.switchable() || p.kind.is_find() {
                            182.
                        } else {
                            164.
                        })
                    .max(56.),
                )
                .min(400.)))
            .w_full();
            body = body.child(list);
        } else if p.kind.switchable() && !p.busy {
            body = body.child(self.picker_empty(p, cx));
        }
        if p.kind.switchable() {
            body = body.child(self.picker_hint(p));
        }
        Some(
            wrap.child(body.on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.dismiss();
                cx.notify()
            }))),
        )
    }
}
