//! Outline rows are derived from the active, version-checked projection.
//! Grid columns and tree keys remain navigable even with the file tree open.
use super::*;
use violet_document::data::{Cell, Model};

struct Row {
    label: String,
    depth: f32,
    active: bool,
    line: Option<usize>,
    cell: Option<Cell>,
}
fn short(text: &Rope, range: Range<usize>) -> String {
    text.byte_slice(range)
        .chars()
        .take(64)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
}
impl Violet {
    fn outline_len(&self) -> usize {
        if self.panes.is_empty() {
            return 0;
        }
        let d = self.current();
        if let Some(book) = self.book() {
            return book.contents.len();
        }
        if self.data_mode()
            && let Some(model) = d.model()
        {
            match model {
                Model::Grid(g) => g.columns(),
                Model::Outline(t) => t.entries.len(),
                Model::Timeline(t) => t.events.len(),
            }
        } else {
            d.doc.outline.len()
        }
    }
    fn heading_row(&self, index: usize) -> Option<Row> {
        let p = self.panes.get(self.active)?;
        let d = self.current();
        let text = d.buffer.text();
        if let Some(book) = self.book() {
            let item = book.contents.get(index)?;
            return Some(Row {
                label: item.label.clone(),
                depth: f32::from(item.depth) * 10.,
                active: false,
                line: None,
                cell: None,
            });
        }
        if self.data_mode()
            && let Some(model) = d.model()
        {
            let selection = model.locate(p.sel.last()?.range().start);
            let (label, depth, cell, active) = match model {
                Model::Grid(g) => {
                    let header = Cell { row: 0, col: index };
                    let mut label = if g.header {
                        g.range(header).map(|r| short(text, r)).unwrap_or_default()
                    } else {
                        String::new()
                    };
                    if label.is_empty() {
                        label = format!("{} {}", self.tr("Column"), index + 1)
                    }
                    let row = if index < g.width(selection.row) {
                        selection.row
                    } else {
                        0
                    };
                    (label, 0., Cell { row, col: index }, selection.col == index)
                }
                Model::Outline(tree) => {
                    let item = tree.entries.get(index)?;
                    let label = if let Some(range) = item.key() {
                        short(text, range).trim_matches('"').into()
                    } else if item.parent().is_none() {
                        format!("$  {}", item.ordinal() + 1)
                    } else {
                        format!("[{}]", item.ordinal())
                    };
                    (
                        label,
                        f32::from(item.depth.min(9)) * 10.,
                        Cell { row: index, col: 0 },
                        selection.row == index,
                    )
                }
                Model::Timeline(t) => {
                    let item = t.events.get(index)?;
                    let label = item.preview(text, 54);
                    (
                        format!("{}  {}", index + 1, label),
                        0.,
                        Cell { row: index, col: 0 },
                        selection.row == index,
                    )
                }
            };
            return Some(Row {
                label,
                depth,
                active,
                line: None,
                cell: Some(cell),
            });
        }
        let doc = &d.doc;
        let (line, title) = doc.outline.get(index)?;
        let line = *line;
        let current = doc
            .outline
            .partition_point(|(n, _)| *n <= text.byte_to_line(p.cursor()))
            .checked_sub(1);
        let code =
            matches!(&d.analysis,Analysis::Code(ext) if !matches!(ext.as_str(),"tex"|"latex"));
        let depth = if code {
            let prefix = text.line(line.min(text.len_lines() - 1));
            prefix
                .chars()
                .take(16)
                .take_while(|c| matches!(c, ' ' | '\t'))
                .map(|c| if c == '\t' { 12. } else { 3. })
                .sum()
        } else {
            doc.rows.heading(line).saturating_sub(1) as f32 * 12.
        };
        Some(Row {
            label: title.clone(),
            depth,
            active: current == Some(index),
            line: code.then_some(line + 1),
            cell: None,
        })
    }
    fn visit_heading(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(item) = self.heading_row(index) else {
            return;
        };
        if self.book().is_some() {
            self.select_book_toc(index);
        } else if let Some(cell) = item.cell {
            if !self.select_cell(cell)
                && let Some(Model::Grid(grid)) = self.current().model()
                && let Some(row) = (0..grid.rows()).find(|&n| cell.col < grid.width(n))
            {
                self.select_cell(Cell { row, ..cell });
            }
        } else if let Some((n, _)) = self.current().doc.outline.get(index) {
            self.switch(self.pane().path.clone(), Some(*n + 1), false, true);
        }
        self.docks.close_drawers();
        cx.notify()
    }
    pub(super) fn outline(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        if self.notes_open() {
            return self.notes_panel(cx);
        }
        let count = self.outline_len();
        let title = if self.book().is_some() {
            "Book contents"
        } else if self.data_mode() && self.current().template().is_some_and(|s| s.is_table()) {
            "Columns"
        } else {
            "Outline"
        };
        let list = uniform_list(
            "outline-list",
            count,
            cx.processor(move |v, range: Range<usize>, _, cx| {
                let active = v
                    .reading()
                    .and_then(|r| r.current_toc(v.pane().view.anchor));
                range
                    .filter_map(|index| {
                        let mut item = v.heading_row(index)?;
                        item.active |= active == Some(index);
                        Some(
                            row()
                                .id(("heading", index))
                                .w_full()
                                .h(px(29.))
                                .text_size(px(13.))
                                .rounded(px(4.))
                                .pl(px(item.depth + 10.))
                                .pr_2()
                                .gap_2()
                                .cursor_pointer()
                                .text_color(rgb(if item.active { t.link } else { t.muted }))
                                .when(item.active, |d| d.bg(rgb(t.active)))
                                .hover(move |d| d.bg(rgb(t.hover)))
                                .child(space().truncate().child(item.label.clone()))
                                .when_some(item.line, |d, n| {
                                    d.child(
                                        div()
                                            .text_color(rgb(t.faint))
                                            .text_size(px(11.))
                                            .child(n.to_string()),
                                    )
                                })
                                .tooltip(move |_, cx| cx.new(|_| Tip(item.label.clone(), t)).into())
                                .on_click(
                                    cx.listener(move |v, _, _, cx| v.visit_heading(index, cx)),
                                ),
                        )
                    })
                    .collect()
            }),
        )
        .flex_1()
        .w_full();
        div()
            .w(px(workbench::OUTLINE))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(rgb(t.panel))
            .border_l_1()
            .border_color(rgb(t.line))
            .child(
                row()
                    .px_2()
                    .gap_2()
                    .h(px(36.))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(rgb(t.line))
                    .child(icon(Icon::ListTree, 15.).text_color(rgb(t.faint)))
                    .child(
                        space()
                            .text_size(px(13.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.tr(title)),
                    )
                    .when(self.reading().is_some(), |s| {
                        s.child(self.tool("annotations", Icon::MessagesSquare, false, cx))
                    })
                    .child(self.tool("outline", Icon::X, false, cx)),
            )
            .when(count == 0, |s| {
                s.child(
                    div()
                        .px_3()
                        .py_4()
                        .text_size(px(13.))
                        .text_color(rgb(t.faint))
                        .child(self.tr("No outline for this document")),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .px_1()
                    .pt_1()
                    .child(list),
            )
    }
}
