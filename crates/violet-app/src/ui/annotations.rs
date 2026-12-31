//! The same controls and list for PDF and reflowable books.
use super::*;

impl Violet {
    pub(crate) fn unit_button(
        &self,
        page: usize,
        total: usize,
        busy: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let tip = self.hint("line", "Go to chapter or page");
        row()
            .id("reading-unit")
            .gap_1()
            .px_1()
            .h(px(26.))
            .rounded(px(4.))
            .cursor_pointer()
            .text_color(rgb(t.link))
            .hover(move |s| s.bg(rgb(t.hover)))
            .child(if busy {
                "…".to_string()
            } else {
                format!("{page} / {total}")
            })
            .child(icon(Icon::ChevronDown, 12.))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
            .on_click(cx.listener(|v, _, w, cx| v.command("reading-go", w, cx)))
    }

    pub(crate) fn annotation_tools(
        &self,
        base: Div,
        wide: bool,
        cite_label: bool,
        cx: &Context<Self>,
    ) -> Div {
        let mut bar = base;
        for (id, text, symbol) in [
            ("highlight", "Highlight", Icon::PencilLine),
            ("add-note", "Comment", Icon::MessageSquare),
            ("annotations", "Annotations", Icon::MessagesSquare),
            ("cite", "Cite", Icon::CornerDownRight),
        ] {
            let on = id == "annotations" && self.notes_open();
            bar = bar.child(if wide || (id == "cite" && cite_label) {
                self.text_tool(id, text, symbol, on, cx)
            } else {
                self.tool(id, symbol, on, cx)
            });
        }
        bar
    }

    pub(super) fn notes_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let reader = self.reading().unwrap();
        let count = reader.notes.entries.len();
        let head = row()
            .px_2()
            .gap_2()
            .h(px(36.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(t.line))
            .child(icon(Icon::MessagesSquare, 15.).text_color(rgb(t.link)))
            .child(
                space()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{}  {count}", self.tr("Annotations"))),
            )
            .child(self.tool("outline", Icon::ListTree, false, cx))
            .child(self.tool("annotations", Icon::X, false, cx));
        let list = uniform_list(
            "annotations-list",
            count.saturating_sub(usize::from(reader.focus.is_some())),
            cx.processor(|v, range: Range<usize>, _, cx| {
                let Some(r) = v.reading() else {
                    return Vec::new();
                };
                range
                    .filter_map(|i| {
                        let i = i + usize::from(r.focus.is_some_and(|expanded| i >= expanded));
                        let item = r.notes.entries.get(i)?;
                        let section = match &r.book {
                            Some(b) if b.format != "CBZ" => "Chapter",
                            _ => "Page",
                        };
                        let position = format!("{} {}", v.tr(section), item.unit + 1);
                        Some(v.note_row(item, position, item.unit == r.unit, cx))
                    })
                    .collect()
            }),
        )
        .when_some(self.docks.note_scroll.as_ref(), |s, scroll| {
            s.track_scroll(scroll)
        })
        .flex_1()
        .w_full();
        let info = if reader.damaged {
            "Cannot read annotations. Original data preserved."
        } else if reader.saving {
            "Saving…"
        } else if count == 0 {
            if reader.book.is_none() {
                "Drag an area or select text, then highlight or comment. You can also comment on a page."
            } else {
                "Select a passage and choose Highlight or Comment. Click a note to return to its place."
            }
        } else {
            "Saved locally · source unchanged"
        };
        div()
            .w(px(workbench::OUTLINE))
            .h_full()
            .min_h_0()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(t.panel))
            .border_l_1()
            .border_color(rgb(t.line))
            .text_size(px(13.))
            .child(head)
            .child(
                div()
                    .p_2()
                    .text_size(px(12.))
                    .text_color(rgb(if reader.damaged { t.error } else { t.faint }))
                    .child(self.tr(info)),
            )
            .when_some(
                reader.focus.and_then(|i| reader.notes.entries.get(i)),
                |d, note| d.child(self.note_detail(note, cx)),
            )
            .child(list)
            .when(count > 0, |d| {
                d.child(
                    row()
                        .border_t_1()
                        .border_color(rgb(t.line))
                        .p_1()
                        .child(self.text_tool(
                            "export-notes",
                            "Export to Markdown",
                            Icon::FilePlus,
                            false,
                            cx,
                        )),
                )
            })
    }

    fn note_actions(
        &self,
        item: &reading::Note,
        position: String,
        here: bool,
        expanded: bool,
        cx: &Context<Self>,
    ) -> Div {
        let color = item.tint();
        let t = self.theme;
        let id = item.id;
        let mut controls = row().h(px(29.)).pl_2().pr_1().child(
            space()
                .id("jump-to-mark")
                .cursor_pointer()
                .truncate()
                .on_click(cx.listener(move |v, _, w, cx| v.note_action(id, "jump", w, cx)))
                .text_color(rgb(if here { t.link } else { t.faint }))
                .text_size(px(11.))
                .child(position),
        );
        for (act, symbol, label) in [
            ("cite", Icon::CornerDownRight, "Insert citation into note"),
            ("color", Icon::Circle, "Change highlight color"),
            ("edit", Icon::SquarePen, "Edit comment"),
            ("remove", Icon::Trash2, "Delete annotation"),
        ] {
            controls = controls.child(
                action(act, symbol, self.tr(label), t, false)
                    .when(act == "color", |s| s.text_color(rgb(color)))
                    .on_click(cx.listener(move |v, _, w, cx| v.note_action(id, act, w, cx))),
            );
        }
        controls.when(expanded, |d| {
            d.child(
                action(
                    "hide-detail",
                    Icon::ChevronUp,
                    self.tr("Hide detail"),
                    t,
                    false,
                )
                .on_click(cx.listener(|v, _, _, cx| {
                    v.focus_note(None);
                    cx.notify();
                })),
            )
        })
    }

    fn note_detail(&self, note: &reading::Note, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let id = note.id;
        let quote = if note.quote.is_empty() {
            self.tr("Page note").to_owned()
        } else {
            note.quote.clone()
        };
        let label = if self.book().is_some_and(|b| b.format != "CBZ") {
            "Chapter"
        } else {
            "Page"
        };
        let position = format!("{} {}", self.tr(label), note.unit + 1);
        let single = self.reading().is_some_and(|r| r.notes.entries.len() == 1);
        div()
            .mx_2()
            .mb_1()
            .py_1()
            .rounded(px(4.))
            .bg(rgb(t.raised))
            .border_l_2()
            .border_color(rgb(note.tint()))
            .flex_shrink_0()
            .child(self.note_actions(note, position, true, true, cx))
            .child(
                div()
                    .px_2()
                    .id(("annotation-detail", id))
                    .max_h(px((self.docks.frame.height
                        * if single { 0.52 } else { 0.30 })
                    .clamp(48., 430.)))
                    .overflow_y_scroll()
                    .pb_2()
                    .child(
                        div()
                            .text_color(rgb(t.muted))
                            .text_size(px(12.))
                            .id("go-to-passage")
                            .cursor_pointer()
                            .hover(move |s| s.text_color(rgb(t.link)))
                            .on_click(
                                cx.listener(move |v, _, w, cx| v.note_action(id, "jump", w, cx)),
                            )
                            .child(quote),
                    )
                    .when(note.comment.is_empty(), |d| {
                        d.child(
                            div()
                                .pt_1()
                                .id("comment-now")
                                .text_color(rgb(t.link))
                                .cursor_pointer()
                                .child(self.tr("Add comment…"))
                                .on_click(
                                    cx.listener(move |v, _, w, cx| {
                                        v.note_action(id, "edit", w, cx)
                                    }),
                                ),
                        )
                    })
                    .when(!note.comment.is_empty(), |d| {
                        d.child(div().pt_2().child(note.comment.clone()))
                    }),
            )
    }

    fn note_row(
        &self,
        item: &reading::Note,
        position: String,
        here: bool,
        cx: &Context<Self>,
    ) -> Div {
        let color = item.tint();
        let t = self.theme;
        let id = item.id;
        let quote = if item.quote.is_empty() {
            self.tr("Page note").to_owned()
        } else {
            item.quote.replace(['\n', '\r'], " ")
        };
        let tip = format!(
            "{}\n{}",
            quote,
            item.comment.chars().take(390).collect::<String>()
        );
        let snippet = if item.comment.is_empty() {
            self.tr("Add comment…").to_owned()
        } else {
            item.comment
                .chars()
                .take(128)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect()
        };
        let open = div()
            .id("note-position")
            .px_2()
            .cursor_pointer()
            .overflow_hidden()
            .child(
                div()
                    .truncate()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(quote),
            )
            .child(
                div()
                    .id("note-snippet")
                    .truncate()
                    .text_color(rgb(if item.comment.is_empty() {
                        t.link
                    } else {
                        t.text
                    }))
                    .when(item.comment.is_empty(), |d| {
                        d.on_click(cx.listener(move |v, _, w, cx| {
                            cx.stop_propagation();
                            v.note_action(id, "edit", w, cx)
                        }))
                    })
                    .child(snippet),
            )
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
            .on_click(cx.listener(move |v, _, w, cx| v.note_action(id, "jump", w, cx)));
        let controls = self.note_actions(item, position, here, false, cx);
        div().h(px(84.)).px_2().py_1().child(
            div()
                .id(("reading-note", id))
                .h_full()
                .pt_1()
                .border_l_2()
                .border_color(rgb(color))
                .rounded(px(4.))
                .bg(rgb(t.raised))
                .hover(move |d| d.bg(rgb(t.hover)))
                .child(open)
                .child(controls),
        )
    }
}
