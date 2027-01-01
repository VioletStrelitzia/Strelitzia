//! Confirmation text and keyboard selection use the same list of choices.
use super::*;
impl Violet {
    fn question_title(&self, question: &Dialog) -> String {
        let cn = self.chinese();
        match question {
            Dialog::ChangedBook(..) => self
                .tr("Book changed. Open the page without the old annotation?")
                .into(),
            Dialog::DeleteNote(_, _) => self.tr("Delete this annotation?").into(),
            Dialog::SavingNote | Dialog::Finishing(_) => self.tr("Saving…").into(),
            Dialog::DiscardNote(_) => self.tr("Discard this comment?").into(),
            Dialog::Preview(_, tool) => {
                if cn {
                    format!("用本机 Python 和 {tool} 预览数据？")
                } else {
                    format!("Preview with local Python and {tool}?")
                }
            }
            Dialog::Run(check) => {
                let path = &check.path;
                let name = check.module.runner().unwrap().label;
                if cn {
                    format!("在本机运行“{}” · {name}", self.tab_title(path))
                } else {
                    format!("Run {} locally · {name}", self.tab_title(path))
                }
            }
            Dialog::About => format!(
                "{APP_VERSION}  ·  {}  ·  Markdown {MARKDOWN_ENGINE}",
                modules::edition()
            ),
            Dialog::Saving => {
                let Some(batch) = self.save_all.as_ref() else {
                    return self.tr("Saving…").into();
                };
                let Some((i, p)) = batch.position() else {
                    return String::new();
                };
                format!(
                    "{}  {i} / {}    {}",
                    self.tr("Saving…"),
                    batch.total,
                    self.tab_title(p)
                )
            }
            Dialog::PendingValue(commands::AfterValue::Drop(..)) => self
                .tr("Apply your edit before opening the dropped files?")
                .to_owned(),
            Dialog::PendingValue(_) => self.tr("Apply this edit to the document?").to_owned(),
            Dialog::EraseMatches(_, n) | Dialog::EraseInFile(_, n) => {
                if cn {
                    format!("删除选中的 {n} 处匹配内容？")
                } else {
                    format!("Remove {n} selected matches?")
                }
            }
            Dialog::SourceReplace => self.tr("Switch to source for replacement?").into(),
            Dialog::Delete(path, dir) => {
                if cn {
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
                }
            }
            Dialog::Close(p) => {
                if cn {
                    format!("保存对“{}”的修改？", self.tab_title(p))
                } else {
                    format!("Save changes to {}?", self.tab_title(p))
                }
            }
            Dialog::Quit => {
                let n = self.docs.values().filter(|d| d.unsaved()).count();
                if cn {
                    format!("退出前保存 {n} 份文档的修改？")
                } else {
                    format!(
                        "Save changes to {n} {} before quitting?",
                        if n == 1 { "document" } else { "documents" }
                    )
                }
            }
            Dialog::Conflict(p, _) => {
                if let Some(host) = ws::host(p) {
                    if cn {
                        format!("“{}”已在 {host} 上更改", filename(p))
                    } else {
                        format!("{} changed on {host}", filename(p))
                    }
                } else if cn {
                    format!("“{}”已在磁盘上更改", filename(p))
                } else {
                    format!("{} has changed on disk", filename(p))
                }
            }
        }
    }
    fn run_details(&self, mut panel: Div, dialog: &Dialog) -> Div {
        let t = self.theme;
        if let Dialog::Run(check) = dialog {
            let runner = check.module.runner().unwrap();
            let path = &check.path;
            let Some(tool) = &check.tool else {
                return panel.child(div().text_size(px(13.)).text_color(rgb(t.warning))
                    .child(format!("{} · {}", runner.tools, self.tr("Not found on PATH"))))
                    .child(div().text_size(px(13.)).text_color(rgb(t.muted))
                        .child(self.tr("Install the tool and restart Strelitzia if PATH changes. Nothing has run.")));
            };
            panel = panel.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(t.muted))
                    .child(ws::display_path(tool)),
            );
            panel = panel.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(t.focus))
                    .child(format!(
                        "{}   ·   {}",
                        runner.tools,
                        if untitled(path) {
                            self.tr("Temporary folder").to_string()
                        } else {
                            ws::display_path(path)
                        }
                    )),
            );
            if check.install {
                panel =
                    panel.child(div().text_size(px(13.)).text_color(rgb(t.muted)).child(
                        self.tr("Enable the included language module. No download is needed."),
                    ));
            }
            if check.snapshot && !untitled(path) {
                panel = panel.child(div().text_size(px(13.)).text_color(rgb(t.warning)).child(
                    self.tr("Unsaved changes run from a temporary copy. Local imports may differ."),
                ));
            }
        }
        panel
    }
    pub(super) fn question(&self, dialog: &Dialog, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let size = w.viewport_size();
        let h = f32::from(size.height);
        let buttons = dialog.choices().iter().enumerate().map(|(i, &label)| {
            let focused = self.dialog_index == i;
            let danger = matches!(
                label,
                "Delete" | "Discard" | "Discard all" | "Overwrite" | "Remove matches" | "Reload"
            );
            let primary = matches!(
                label,
                "Save"
                    | "Save and quit"
                    | "Replace in source"
                    | "Close"
                    | "Apply"
                    | "Run"
                    | "Preview data"
                    | "Install and run"
            );
            row()
                .id(label)
                .px_3()
                .h(px(32.))
                .rounded(px(5.))
                .cursor_pointer()
                .text_size(px(13.))
                .bg(rgb(if primary { t.link } else { t.raised }))
                .border_1()
                .border_color(rgb(if focused {
                    t.focus
                } else {
                    if primary { t.link } else { t.line }
                }))
                .text_color(rgb(if primary {
                    t.paper
                } else if danger {
                    t.error
                } else {
                    t.text
                }))
                .hover(move |s| s.bg(rgb(if primary { t.text } else { t.hover })))
                .on_click(cx.listener(move |v, _, w, cx| v.answer(label, w, cx)))
                .child(self.tr(label))
        });
        let about = matches!(dialog, Dialog::About);
        let title = self.question_title(dialog);
        let heading = if about {
            row().gap_3().child(frame::mark(56.)).child(
                div()
                    .flex()
                    .flex_col()
                    .child(self.wordmark(30.).line_height(px(36.)))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .text_color(rgb(t.faint))
                            .child(title),
                    ),
            )
        } else {
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(16.))
                .line_height(px(23.))
                .max_h(px(69.))
                .overflow_hidden()
                .child(title)
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .bg(rgb(t.paper))
            .rounded(px(9.))
            .shadow_lg()
            .border_1()
            .border_color(rgb(t.line))
            .p_4()
            .gap_3()
            .w((size.width - px(28.)).min(px(if about { 408. } else { 526. })))
            .child(heading);
        panel = self.run_details(panel, dialog);
        let note = match dialog {
            Dialog::Preview(..) => Some(
                "Use the installed library for this file only. Read up to 1,000 rows and 128 columns per preview. No packages will be installed.",
            ),
            Dialog::Run(c) if c.tool.is_none() => None,
            Dialog::Run(c) if untitled(&c.path) => Some(
                "Only run trusted code. The example runs with your permissions in a temporary folder.",
            ),
            Dialog::Run(_) => Some(
                "Only run trusted code. It has your permissions and runs in the file’s folder.",
            ),
            Dialog::About => Some("A lightweight personal editing workstation for the AI era."),
            Dialog::SourceReplace => {
                Some("Replacement changes the underlying text, including separators and quotes.")
            }
            Dialog::PendingValue(_) => {
                Some("Apply keeps your edit in the document. Discard removes just this edit.")
            }
            Dialog::EraseMatches(..) | Dialog::EraseInFile(..) => {
                Some("The replacement is empty. Changes stay in buffers until you save.")
            }
            Dialog::Delete(..) => Some("This item will not go to the trash."),
            Dialog::Conflict(..) => Some("Compare or save a copy before replacing your changes."),
            Dialog::Saving => {
                Some("Cancelling keeps completed saves and leaves the other documents open.")
            }
            _ => None,
        };
        if let Some(label) = note {
            panel = panel.child(
                div()
                    .text_size(px(13.))
                    .text_color(rgb(t.muted))
                    .child(self.tr(label)),
            )
        }
        if matches!(dialog, Dialog::Quit | Dialog::Close(_)) {
            let mut list = div()
                .id("dirty-list")
                .max_h(px((h - 170.).clamp(72., 257.)))
                .overflow_y_scroll()
                .rounded(px(5.))
                .bg(rgb(t.panel));
            for p in self.tabs.iter().filter(|p| match dialog {
                Dialog::Close(target) => *p == target,
                _ => self.docs.get(*p).is_some_and(FileDoc::unsaved),
            }) {
                let Some(doc) = self.docs.get(p) else {
                    continue;
                };
                let desc = if untitled(p) {
                    self.tr("Choose a location on save").into()
                } else {
                    self.parent_label(p, 36)
                };
                let tip = if untitled(p) {
                    self.tab_title(p)
                } else {
                    ws::display_path(p)
                };
                list = list.child(
                    row()
                        .id(("unsaved", doc.generation))
                        .w_full()
                        .px_2()
                        .h(px(36.))
                        .gap_2()
                        .child(icon(file_icon(p), 15.).text_color(rgb(t.warning)))
                        .child(space().truncate().child(self.tab_title(p)))
                        .child(
                            div()
                                .truncate()
                                .max_w(relative(0.52))
                                .text_size(px(12.))
                                .text_color(rgb(t.faint))
                                .child(desc),
                        )
                        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into()),
                );
            }
            panel = panel.child(list);
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x08080555))
            .flex()
            .justify_center()
            .items_center()
            .child(panel.child(row().justify_end().flex_wrap().gap_2().children(buttons)))
    }
}
