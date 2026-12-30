//! Controls and error states shared by the grid and the syntax tree.
use super::*;
use violet_document::data::{Cell, Issue, Model, Template};

fn prefix(text: &Rope, range: Range<usize>, limit: usize) -> String {
    let mut label = text
        .byte_slice(range.clone())
        .chars()
        .take(limit)
        .collect::<String>();
    if label.len() < range.len() {
        label.push('…');
    }
    label
        .replace("\r\n", "↵")
        .replace(['\r', '\n'], "↵")
        .replace('\t', "⇥")
}

fn value_location(model: &Model, source: &Rope, cell: Cell) -> (String, bool) {
    let mut group = false;
    let location = match model {
        Model::Timeline(_) => return (String::new(), false),
        Model::Grid(grid) => {
            let mut label = format!("R{}  C{}", cell.row + 1, cell.col + 1);
            if grid.header
                && cell.row != 0
                && let Some(r) = grid.range(Cell {
                    row: 0,
                    col: cell.col,
                })
            {
                label.push_str("   ");
                label.push_str(&prefix(source, r, 42));
            }
            label
        }
        Model::Outline(tree) => {
            let mut at = Some(cell.row);
            let mut parts = Vec::new();
            group = tree.entries[cell.row].children != 0;
            while let Some(i) = at {
                if parts.len() == 5 {
                    parts.push("…".into());
                    break;
                }
                let e = &tree.entries[i];
                let label = if let Some(r) = e.key() {
                    prefix(source, r, 36)
                } else if e.parent().is_none()
                    && e.next as usize == tree.entries.len()
                    && e.ordinal() == 0
                {
                    "$".into()
                } else {
                    format!("[{}]", e.ordinal())
                };
                parts.push(label);
                at = e.parent();
            }
            parts.reverse();
            parts.join("  ›  ")
        }
    };
    (location, group)
}

impl Violet {
    pub(super) fn data_hint(&self, label: &str, key: &str, ctrl: bool) -> String {
        if key == "c" {
            return self.hint("copy", label);
        }
        let binding = if ctrl { "Ctrl+Enter" } else { "Enter" };
        format!("{}  ·  {binding}", self.tr(label))
    }
    /// Keep the current location and the truncated cell's contents available
    /// even when its key or column heading has scrolled off screen.
    pub(super) fn data_bar(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let pane = &self.panes[i];
        let d = &self.docs[&pane.path];
        let mut bar = row()
            .h(px(32.))
            .flex_shrink_0()
            .border_t_1()
            .border_color(rgb(t.line))
            .px_2()
            .gap_2()
            .bg(rgb(t.panel))
            .overflow_hidden()
            .text_size(px(12.))
            .text_color(rgb(t.muted));
        let Some(s) = d.doc.snapshot() else {
            return bar;
        };
        let source = &s.source;
        let cell = s.model.locate(pane.sel.last().unwrap().range().start);
        let (location, group) = if d.workbook.is_some() {
            let label = pane.rectangle(cell).map_or_else(
                || sheets::address(cell),
                |(a, b)| {
                    format!(
                        "{}:{}   ·   {} × {}",
                        sheets::address(a),
                        sheets::address(b),
                        b.row - a.row + 1,
                        b.col - a.col + 1
                    )
                },
            );
            (label, false)
        } else {
            value_location(&s.model, source, cell)
        };
        let position = self.match_number(i);
        let value = if pane.cell_anchor.is_some() {
            self.hint("copy", "Copy cells")
        } else if let Some(hit) = pane.highlight.as_ref().filter(|_| d.model().is_some()) {
            let csv = matches!(s.model, Model::Grid(_));
            let field = s.model.range(cell);
            if let Some(text) = field
                .as_ref()
                .filter(|r| r.start <= hit.start && hit.end <= r.end)
                .and_then(|r| violet_document::data::matched_text(source, r.clone(), hit, csv))
            {
                text.text
            } else {
                let preview =
                    violet_document::data::matched_text(source, 0..source.len_bytes(), hit, false);
                format!(
                    "{} · {}",
                    self.tr("Source match"),
                    preview.map_or_else(String::new, |s| s.text)
                )
            }
        } else if let Some(m) = d.workbook.as_ref() {
            let preview = s
                .model
                .range(cell)
                .map_or_else(String::new, |r| prefix(source, r, 192));
            if let Some(f) = m.view.formula(cell) {
                if preview.starts_with('=') {
                    preview
                } else {
                    format!(
                        "{preview}     fx   ={}",
                        f.chars().take(192).collect::<String>()
                    )
                }
            } else {
                preview
            }
        } else if group {
            String::new()
        } else {
            s.model
                .range(cell)
                .map_or_else(String::new, |r| prefix(source, r, 192))
        };
        bar = bar
            .child(
                div()
                    .max_w(relative(0.42))
                    .truncate()
                    .text_color(rgb(t.link))
                    .child(location),
            )
            .child(
                space()
                    .font(self.fonts.mono.clone())
                    .truncate()
                    .child(value),
            );
        if d.model().is_none() {
            return bar.child(self.tr("Updating…"));
        }
        for (label, icon_name, key, ctrl) in [
            (
                if pane.cell_anchor.is_some() {
                    "Copy cells"
                } else {
                    "Copy value"
                },
                Icon::Copy,
                "c",
                true,
            ),
            ("Show source", Icon::CodeXml, "enter", true),
            (
                if group {
                    "Fold / unfold block"
                } else {
                    "Edit value"
                },
                if group {
                    Icon::ListTree
                } else {
                    Icon::PencilLine
                },
                "enter",
                false,
            ),
        ] {
            if d.workbook.is_some() && key == "enter" {
                continue;
            }
            if !ctrl && !group && (d.readonly || pane.mode == Mode::Reading) {
                continue;
            }
            let title = self.tr(label).to_owned();
            let hint = self.data_hint(label, key, ctrl);
            bar = bar.child(
                row()
                    .id((label, i))
                    .px_1()
                    .h(px(24.))
                    .gap_1()
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .child(icon(icon_name, 14.))
                    .when(
                        (!ctrl || key == "enter" && position.is_some())
                            && self.panes.len() == 1
                            && self.docks.frame.center > 650.,
                        |d| d.child(title),
                    )
                    .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if i >= v.panes.len() {
                            return;
                        }
                        v.dismiss();
                        v.active = i;
                        v.focus.focus(w, cx);
                        if v.data_mode() {
                            v.data_key(key, ctrl, false, cx);
                        }
                        cx.notify();
                    })),
            );
        }
        bar
    }

    pub(super) fn data_header(
        &self,
        mut head: Div,
        i: usize,
        template: Template,
        cx: &Context<Self>,
    ) -> Div {
        let p = &self.panes[i];
        let t = self.theme;
        let d = &self.docs[&p.path];
        if self.pane_width(i) > 620.
            && p.mode != Mode::Source
            && let Some(model) = d.doc.snapshot().map(|s| &s.model)
        {
            let count = match model {
                Model::Timeline(trace) => format!("{} {}", trace.events.len(), self.tr("events")),
                Model::Grid(grid) => format!("{} × {}", grid.rows(), grid.columns()),
                Model::Outline(tree) => {
                    if self.chinese() {
                        format!("{} 项", tree.entries.len())
                    } else {
                        format!("{} entries", tree.entries.len())
                    }
                }
            };
            head = head.child(div().mr_2().text_color(rgb(t.faint)).child(count));
        }
        if self.active != i {
            return head;
        }
        let data = p.mode != Mode::Source;
        head = head.child(self.mode_button("source", Icon::CodeXml, "Source", !data, cx));
        if template.is_table() {
            head = head.child(self.mode_button("data", Icon::Table2, "Table", data, cx));
        } else {
            head = head.child(self.mode_button(
                "structure",
                Icon::ListTree,
                "Structure",
                data && d.schema.is_none(),
                cx,
            ));
            if trajectory::json(template.format) && d.supports_traces() {
                head = head
                    .child(self.mode_button(
                        "trace-view",
                        Icon::MessagesSquare,
                        "Trajectory",
                        data && d.schema.is_some(),
                        cx,
                    ))
                    .child(self.tool("trajectory", Icon::ChevronDown, false, cx));
            }
        }
        head.child(self.tool("read", Icon::BookOpen, p.mode == Mode::Reading, cx))
    }

    pub(super) fn data_notice(&self, i: usize, doc: &FileDoc, cx: &Context<Self>) -> Div {
        let t = self.theme;
        if doc.schema.is_some()
            && doc.buffer.revision() == 0
            && self
                .first_trace
                .as_ref()
                .is_some_and(|(p, _)| *p == self.panes[i].path)
        {
            return self.trace_preview();
        }
        let message = if matches!(doc.parse, ParseState::Ready) {
            match doc.doc.data.as_deref() {
                Some(Err(Issue::Invalid(pos))) => {
                    let text = doc.buffer.text();
                    let line = text.byte_to_line((*pos).min(text.len_bytes())) + 1;
                    Some(if self.chinese() {
                        format!("第 {line} 行附近的格式有误")
                    } else {
                        format!("Invalid syntax near line {line}")
                    })
                }
                Some(Err(Issue::Empty)) => Some(self.tr("No records yet").into()),
                Some(Err(Issue::Limit)) => Some(self.tr("Too large for this view").into()),
                _ => None,
            }
        } else {
            None
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .text_size(px(14.))
            .text_color(rgb(t.muted))
            .child(
                message
                    .clone()
                    .unwrap_or_else(|| self.tr("Updating…").into()),
            )
            .when(message.is_some(), |d| {
                d.child(
                    row()
                        .id(("view-source", i))
                        .gap_2()
                        .px_3()
                        .py_1()
                        .rounded(px(5.))
                        .bg(rgb(t.raised))
                        .cursor_pointer()
                        .text_color(rgb(t.link))
                        .hover(move |d| d.bg(rgb(t.hover)))
                        .child(icon(Icon::CodeXml, 16.))
                        .child(self.tr("Show source"))
                        .on_click(cx.listener(move |v, _, w, cx| {
                            if i < v.panes.len() {
                                v.active = i;
                                v.command("source", w, cx);
                            }
                        })),
                )
            })
    }
}
impl Violet {
    pub(super) fn value_panel(
        &self,
        p: &Palette,
        edit: data::Edit,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        let t = self.theme;
        let doc = self
            .panes
            .get(self.active)
            .and_then(|a| self.docs.get(&a.path))
            .filter(|d| edit.current(d));
        let snapshot = doc
            .filter(|d| d.model().is_some())
            .and_then(|d| d.doc.snapshot());
        let table = snapshot.is_some_and(|s| matches!(&s.model, Model::Grid(_)));
        let location = snapshot.map_or_else(String::new, |s| {
            value_location(&s.model, &s.source, edit.cell).0
        });
        let label = if table { "Edit cell" } else { "Edit value" };
        let (tip, error) = if doc.is_none() {
            ("Document changed", true)
        } else if !p.note.is_empty() {
            (p.note.as_str(), true)
        } else if table {
            ("Enter to apply", false)
        } else {
            ("Keep quotes around strings · Enter to apply", false)
        };
        let cancel = |v: &mut Violet,
                      _: &gpui::ClickEvent,
                      _: &mut Window,
                      cx: &mut Context<Self>| v.cancel_value(cx);
        let panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .w(px((width - 32.).clamp(268., 586.)))
            .rounded(px(8.))
            .shadow_lg()
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.paper))
            .child(
                row()
                    .gap_2()
                    .child(
                        icon(
                            if table {
                                Icon::Table2
                            } else {
                                Icon::PencilLine
                            },
                            16.,
                        )
                        .text_color(rgb(t.link)),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.tr(label)),
                    )
                    .child(
                        space()
                            .truncate()
                            .text_size(px(13.))
                            .text_color(rgb(t.muted))
                            .child(location),
                    )
                    .child(
                        action("cancel-value", Icon::X, self.tr("Cancel"), t, false)
                            .on_click(cx.listener(cancel)),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .bg(rgb(t.panel))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(rgb(if error { t.error } else { t.focus }))
                    .child(
                        div()
                            .h(px(30.))
                            .w_full()
                            .child(self.palette_field(p, 0, cx)),
                    ),
            )
            .child(
                row()
                    .gap_2()
                    .text_size(px(12.))
                    .child(
                        space()
                            .text_color(rgb(if error { t.error } else { t.faint }))
                            .child(self.tr(tip).to_owned()),
                    )
                    .child(
                        row()
                            .id("value-cancel")
                            .px_3()
                            .h(px(30.))
                            .cursor_pointer()
                            .rounded(px(5.))
                            .bg(rgb(t.raised))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(self.tr("Cancel"))
                            .on_click(cx.listener(cancel)),
                    )
                    .child(
                        row()
                            .id("value-apply")
                            .px_3()
                            .h(px(30.))
                            .cursor_pointer()
                            .rounded(px(5.))
                            .text_color(rgb(t.paper))
                            .bg(rgb(t.link))
                            .hover(move |s| s.bg(rgb(t.text)))
                            .child(self.tr("Apply"))
                            .on_click(cx.listener(|v, _, w, cx| v.choose(false, w, cx))),
                    ),
            )
            .on_mouse_down_out(cx.listener(|v, _, _, cx| v.cancel_value(cx)));
        self.input_surface(div(), cx)
            .on_drop(cx.listener(Self::drop_paths))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x08080555))
            .child(panel)
    }
}
