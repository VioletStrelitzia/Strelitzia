//! One menu for keyboard, overflow and secondary clicks. Never dispatch the
//! normal left-button handler here: it can follow links or toggle a task.
use super::*;
use violet_document::data::Model;

impl Violet {
    pub(crate) fn context_menu(
        &mut self,
        index: usize,
        position: Point<Pixels>,
        at_pointer: bool,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if index >= self.panes.len()
            || self.ime.is_some()
            || self.dialog.is_some()
            || self.remote.attempt.is_some()
        {
            return;
        }
        self.dismiss();
        self.clear_pdf_selection();
        self.drag = None;
        self.active = index;
        let pane = self.pane();
        let doc = self.current();
        if at_pointer {
            if self.data_mode() {
                if let Some(model) = doc.model()
                    && let Some((cell, _)) = pane.view.data_hit(model, position)
                    && model.locate(pane.sel.last().unwrap().range().start) != cell
                {
                    self.select_cell(cell);
                }
            } else if let Some(at) = pane.view.hit(position) {
                let pos = boundary(doc.buffer.text(), at);
                if !pane.sel.iter().any(|s| {
                    let r = s.range();
                    (r.start..=r.end).contains(&pos)
                }) {
                    let p = self.pane_mut();
                    p.sel = vec![Selection::at(pos)];
                    p.highlight = None;
                }
            }
        }
        self.popup = Some(Popup {
            position,
            target: Target::Editor {
                index,
                version: self.current().version(),
            },
            group: Group::Edit,
            selected: None,
            scroll: Default::default(),
        });
        cx.notify();
    }

    pub(super) fn editor_current(&self, index: usize, version: ws::review::Version) -> bool {
        self.active == index
            && self.panes.get(index).is_some_and(|p| {
                self.docs
                    .get(&p.path)
                    .is_some_and(|d| d.version() == version)
            })
    }

    fn menu_group(&self, items: &mut Vec<Entry>, ids: &[&'static str]) {
        let mut divider = !items.is_empty();
        for &id in ids {
            if let Some(spec) = commands::spec(id).filter(|s| s.available(self)) {
                items.push(Entry {
                    id,
                    label: spec.visible_label(self),
                    icon: spec.icon,
                    key: id,
                    divider,
                });
                divider = false;
            }
        }
    }

    fn cell_entries(&self, items: &mut Vec<Entry>) {
        let Some(model) = self.current().model() else {
            return;
        };
        let cell = model.locate(self.pane().sel.last().unwrap().range().start);
        let group = matches!(model, Model::Outline(tree) if tree.entries[cell.row].children!=0);
        let message = matches!(model, Model::Timeline(_));
        let clipped = message
            && self
                .pane()
                .reader
                .as_ref()
                .is_some_and(|r| r.truncated && r.index == cell.row);
        if self.writable() && !clipped || group {
            items.push(Entry {
                id: "edit-value",
                label: if group {
                    "Fold / unfold block"
                } else if message {
                    "Edit message"
                } else {
                    "Edit value"
                },
                icon: if group {
                    Icon::ListTree
                } else {
                    Icon::PencilLine
                },
                key: "Enter",
                divider: false,
            });
        }
        items.push(Entry {
            id: "copy",
            label: if message { "Copy" } else { "Copy value" },
            icon: Icon::Copy,
            key: "copy",
            divider: false,
        });
        items.push(Entry {
            id: "view-value",
            label: "Show source",
            icon: Icon::CodeXml,
            key: "Ctrl+Enter",
            divider: false,
        });
        self.menu_group(
            items,
            &["events", "trace-summary", "trace-redact", "trace-compare"],
        );
    }

    pub(super) fn editor_entries(&self) -> Vec<Entry> {
        let doc = self.current();
        let pane = self.pane();
        let mut items = Vec::new();
        if self.data_mode() {
            self.cell_entries(&mut items);
        } else {
            self.menu_group(&mut items, &["cut", "copy", "paste", "select-all"]);
            self.menu_group(&mut items, &["run-file", "stop-run"]);
            self.menu_group(&mut items, &["highlight", "add-note", "annotations"]);
            if markdown(&pane.path) && self.writable() && doc.can_parse() {
                let (list, table) = doc.doc.writing_targets(doc.buffer.text(), pane.cursor());
                if list {
                    self.menu_group(&mut items, &["task"])
                }
                if table && pane.sel.len() == 1 {
                    self.menu_group(
                        &mut items,
                        &[
                            "table-insert-row",
                            "table-insert-column",
                            "table-delete-row",
                            "table-delete-column",
                        ],
                    );
                }
            }
            self.menu_group(
                &mut items,
                &["definition", "declarations", "references", "symbols"],
            );
            if self.writable() {
                self.menu_group(&mut items, &["format", "comment"]);
            }
        }
        let history = match (doc.buffer.can_undo(), doc.buffer.can_redo()) {
            (true, true) => &["undo", "redo"][..],
            (true, false) => &["undo"],
            (false, true) => &["redo"],
            _ => &[],
        };
        self.menu_group(&mut items, history);
        self.menu_group(&mut items, &["find", "replace"]);
        if !self.data_mode() {
            self.menu_group(&mut items, &["line", "wrap", "backlinks", "outline"]);
        }
        self.menu_group(&mut items, &["save-as"]);
        if !untitled(&pane.path)
            && !compare::virtual_file(&pane.path)
            && !log_view::is_log(&pane.path)
        {
            items.push(Entry {
                id: "copy-path",
                label: "Copy path",
                icon: Icon::Copy,
                key: "",
                divider: false,
            });
            items.push(Entry {
                id: "reveal",
                label: "Reveal in file tree",
                icon: Icon::FolderOpen,
                key: "",
                divider: false,
            });
        }
        items
    }

    pub(super) fn perform_editor_action(
        &mut self,
        item: Entry,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match item.id {
            "edit-value" | "view-value" if self.data_mode() => {
                self.data_key("enter", item.id == "view-value", false, cx)
            }
            "copy-path" => cx.write_to_clipboard(ClipboardItem::new_string(ws::display_path(
                &self.pane().path,
            ))),
            "reveal" => self.reveal_tab(self.pane().path.clone()),
            id if commands::spec(id).is_some_and(|s| s.available(self)) => self.command(id, w, cx),
            _ => {}
        }
    }
}
