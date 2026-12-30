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
        let wrap = div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px((height * 0.1).min(76.)))
            .bg(rgba(0x00000033))
            .occlude();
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
            let (title, options) = match dialog {
                Dialog::About => (
                    format!(
                        "Strelitzia  ·  {}  ·  {}",
                        env!("CARGO_PKG_VERSION"),
                        modules::edition()
                    ),
                    vec!["Close"],
                ),
                Dialog::SourceReplace => (
                    self.tr("Replacing edits the source text and switches this pane to source.")
                        .to_owned(),
                    vec!["Cancel", "Replace in source"],
                ),
                Dialog::Delete(path, dir) => (
                    if self.chinese() {
                        format!(
                            "永久删除{}“{}”？",
                            if *dir { "空文件夹" } else { "文件" },
                            filename(path)
                        )
                    } else {
                        format!(
                            "Permanently delete {} ‘{}’?",
                            if *dir { "empty folder" } else { "file" },
                            filename(path)
                        )
                    },
                    vec!["Cancel", "Delete"],
                ),
                Dialog::Close(p) => (
                    if self.chinese() {
                        format!("保存对“{}”的修改？", self.tab_title(p))
                    } else {
                        format!("Save changes to {}?", filename(p))
                    },
                    vec!["Cancel", "Discard", "Save"],
                ),
                Dialog::Quit => (
                    self.tr("Unsaved changes in open files").into(),
                    vec!["Cancel", "Discard all"],
                ),
                Dialog::Conflict(p, hash) => (
                    if let Some(host) = ws::host(p) {
                        if self.chinese() {
                            format!("“{}”已在 {host} 上更改", filename(p))
                        } else {
                            format!("{} changed on {host}", filename(p))
                        }
                    } else if self.chinese() {
                        format!("“{}”已在磁盘上更改", filename(p))
                    } else {
                        format!("{} has changed on disk", filename(p))
                    },
                    if hash.is_some() && p.is_absolute() {
                        vec!["Cancel", "Compare", "Reload", "Save as…", "Overwrite"]
                    } else if hash.is_some() {
                        vec!["Cancel", "Reload", "Save as…", "Overwrite"]
                    } else {
                        vec!["Cancel", "Save as…"]
                    },
                ),
            };
            let buttons = options.into_iter().map(|name| {
                row()
                    .id(name)
                    .px_3()
                    .h(px(30.))
                    .rounded(px(5.))
                    .bg(rgb(t.raised))
                    .when(
                        matches!(name, "Delete" | "Discard" | "Discard all" | "Overwrite"),
                        |d| d.text_color(rgb(t.error)),
                    )
                    .when(matches!(name, "Save" | "Replace in source"), |d| {
                        d.bg(rgb(t.active)).text_color(rgb(t.link))
                    })
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .child(self.tr(name))
                    .on_click(cx.listener(move |v, _, w, cx| v.answer(name, w, cx)))
            });
            return Some(
                wrap.child(
                    panel
                        .gap_4()
                        .p_4()
                        .when(matches!(dialog, Dialog::About), |d| {
                            d.child(frame::mark(68.))
                                .child(div().text_color(rgb(t.muted)).child(self.tr(
                                    "A lightweight personal editing workstation for the AI era.",
                                )))
                        })
                        .child(div().child(title))
                        .child(row().flex_wrap().gap_2().justify_end().children(buttons)),
                ),
            );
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
        if p.kind.review() {
            return None;
        }
        if p.message.is_some() {
            return Some(wrap.child(self.message_input(width, height, cx)));
        }
        let mut body = panel.p_1();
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
                        if p.kind == Kind::Connect {
                            Icon::Server
                        } else if matches!(p.kind, Kind::Entry(_) | Kind::Value(_)) {
                            Icon::PencilLine
                        } else if ix == 0 {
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
                        .child(self.tr(if ix == 1 {
                            "With"
                        } else if p.kind == Kind::Quick
                            && p.fields[0].text().chars().next() == Some('>')
                        {
                            "Command"
                        } else {
                            p.kind.title()
                        })),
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
                            } else if matches!(
                                p.kind,
                                Kind::Entry(_) | Kind::Connect | Kind::Value(_)
                            ) {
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
        if matches!(p.kind, Kind::Value(_)) {
            body = body.child(self.value_footer(cx));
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
                            let (sym, left, right) = if p.kind.is_find() {
                                let (snippet, line, column) = v.match_preview(ix)?;
                                (Icon::CornerDownLeft, snippet, format!("{line}:{column}"))
                            } else if let Kind::Events(version) = p.kind {
                                let index = *p.events.get(ix)? as usize;
                                let label = v.event_label(version, index)?;
                                (Icon::MessagesSquare, label, format!("#{}", index + 1))
                            } else {
                                match p.items.get(ix)? {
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
                                    Choice::Open(hit) => (
                                        file_icon(&hit.path),
                                        hit.label.clone(),
                                        if matches!(p.kind, Kind::Complete(_)) {
                                            v.tr("Current file").to_owned()
                                        } else if p.kind != Kind::Quick {
                                            format!("{}:{}", filename(&hit.path), hit.line)
                                        } else {
                                            filename(hit.path.parent().unwrap_or(&hit.path))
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
                                    .child(space().truncate().child(left))
                                    .child(
                                        div()
                                            .max_w(px(190.))
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(rgb(t.faint))
                                            .child(right),
                                    )
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        if let Some(p) = &mut v.palette {
                                            p.index = ix;
                                            v.choose(false, w, cx)
                                        }
                                    })),
                            )
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.query_scroll)
            .h(px((count as f32 * 34.).min(height * 0.55).min(400.)))
            .w_full();
            body = body.child(list);
        }
        Some(
            wrap.child(body.on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.dismiss();
                cx.notify()
            }))),
        )
    }
}
