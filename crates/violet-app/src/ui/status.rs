//! Keep the location and the save state legible before showing optional details.
use super::*;
impl Violet {
    fn save_state(&self, mut status: Div, cx: &Context<Self>) -> Div {
        let t = self.theme;
        if let Some(d) = self.panes.get(self.active).map(|p| &self.docs[&p.path]) {
            let fresh = untitled(&self.pane().path);
            let preview = self.preview.as_ref() == Some(&self.pane().path)
                && !d.unsaved()
                && !d.conflict
                && d.save.is_none();
            let (status_text, color) = if d.conflict {
                ("Conflict", t.error)
            } else if d.save.is_some() {
                ("Saving…", t.focus)
            } else if d.unsaved() {
                ("Unsaved", t.warning)
            } else if preview {
                ("Preview", t.muted)
            } else if d.readonly {
                ("Read only", t.faint)
            } else if fresh {
                (
                    if d.suggestion.is_some() {
                        "Example copy"
                    } else {
                        "New document"
                    },
                    t.muted,
                )
            } else {
                ("Saved", t.faint)
            };
            let can_save = !d.readonly && (d.unsaved() || d.conflict || fresh);
            let hint = self.hint("save", if fresh { "Save as…" } else { "Save" });
            status = status.child(
                row()
                    .id("save-state")
                    .gap_1()
                    .text_color(rgb(color))
                    .child(icon(
                        if d.conflict {
                            Icon::TriangleAlert
                        } else if d.unsaved() {
                            Icon::Circle
                        } else if preview {
                            Icon::Eye
                        } else if d.readonly {
                            Icon::Lock
                        } else if fresh {
                            Icon::File
                        } else {
                            Icon::Check
                        },
                        12.,
                    ))
                    .child(self.tr(status_text))
                    .when(preview, |s| {
                        let tip = self
                            .tr("Keep this tab open when previewing another file")
                            .to_owned();
                        let shown = self.pane().path.clone();
                        s.cursor_pointer()
                            .child(
                                div()
                                    .pl_1()
                                    .text_color(rgb(t.link))
                                    .child(self.tr("Keep open")),
                            )
                            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
                            .on_click(cx.listener(move |v, _, _, cx| {
                                if v.preview.as_ref() == Some(&shown) {
                                    v.preview = None;
                                    cx.notify()
                                }
                            }))
                    })
                    .when(can_save, |s| {
                        s.cursor_pointer()
                            .hover(move |d| d.text_color(rgb(t.link)))
                            .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                            .on_click(cx.listener(|v, _, w, cx| {
                                if !v.panes.is_empty()
                                    && (untitled(&v.pane().path)
                                        || v.current().unsaved()
                                        || v.current().conflict)
                                {
                                    v.command("save", w, cx)
                                }
                            }))
                    }),
            );
        }
        status
    }
    pub(super) fn status(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let width = self.docks.frame.width;
        // Keep status counters monospaced. Their Chinese labels use the
        // same compact fallback as the rest of the UI, including Git updates
        // received after the first frame. Document fonts are independent.
        let mut status_font = self.fonts.mono.clone();
        if self.fonts.sans.fallbacks.is_some() && status_font.fallbacks.is_some() {
            status_font.fallbacks = self.fonts.sans.fallbacks.clone();
        }
        let mut status = row()
            .h(px(24.))
            .border_t_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.panel))
            .px_3()
            .gap_2()
            .text_color(rgb(t.faint))
            .text_size(px(12.))
            .font(status_font)
            .flex_shrink_0()
            .overflow_hidden();
        let path = self
            .panes
            .get(self.active)
            .map(|p| &p.path)
            .or(self.roots.first());
        let host = path.and_then(|p| ws::host(p));
        let id = if host.is_some() {
            "remote"
        } else {
            "workspaces"
        };
        let label = host.map_or_else(|| self.tr("Local").to_owned(), |h| format!("SSH · {h}"));
        let tip = self.hint(id, commands::spec(id).unwrap().label);
        status = status.child(
            row()
                .id("status-place")
                .gap_1()
                .max_w(px(if width < 650. { 95. } else { 200. }))
                .cursor_pointer()
                .hover(move |d| d.text_color(rgb(t.link)))
                .child(icon(
                    if host.is_some() {
                        Icon::Server
                    } else {
                        Icon::Folder
                    },
                    13.,
                ))
                .when(
                    width >= 560. || host.is_some() || self.panes.is_empty(),
                    |s| s.child(div().truncate().child(label)),
                )
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
                .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx))),
        );
        if width >= 510.
            && let Some(repo) = path.and_then(|p| self.repo(p))
        {
            status = status.child(
                row()
                    .id("branch")
                    .gap_1()
                    .max_w(px(if width >= 860. { 240. } else { 120. }))
                    .truncate()
                    .cursor_pointer()
                    .on_click(cx.listener(|v, _, w, cx| v.command("git", w, cx)))
                    .child(icon(Icon::GitBranch, 13.))
                    .child(repo.branch.clone())
                    .when_some(repo.upstream.clone(), |d, upstream| {
                        let label = if self.chinese() {
                            format!("上游：{upstream}")
                        } else {
                            format!("Upstream: {upstream}")
                        };
                        d.tooltip(move |_, cx| cx.new(|_| Tip(label.clone(), t)).into())
                    })
                    .when(width >= 780. && !repo.files().is_empty(), |d| {
                        d.child(if self.chinese() {
                            format!("  {} 项更改", repo.files().len())
                        } else {
                            format!("  {} changed", repo.files().len())
                        })
                    }),
            );
        }
        status = self.save_state(status, cx);
        status = status.child(space().truncate().text_color(rgb(t.link)).child(
            if !self.panes.is_empty() && matches!(self.message.as_str(), "Saved" | "Saving…") {
                String::new()
            } else {
                self.tr(&self.message).to_owned()
            },
        ));
        if let Some(s) = self.sheet() {
            let view = &s.view;
            let schema = s.book.format == "Parquet" && s.index == 0 && !s.filtered();
            return status
                .child(s.book.format)
                .when(width >= 620. && !view.detail.is_empty(), |d| {
                    d.child(if schema {
                        view.detail.replace(" RG", self.tr(" row groups"))
                    } else {
                        format!("{} {}", self.tr("Original shape"), view.detail)
                    })
                })
                .when(view.partial, |d| {
                    d.child(
                        div()
                            .text_color(rgb(self.theme.warning))
                            .child(self.tr("Partial preview")),
                    )
                })
                .when(s.filtered(), |d| d.child(self.tr("Filtered")))
                .when(
                    !schema
                        && (view.detail.is_empty() || s.filtered() || view.partial || width < 620.),
                    |d| {
                        d.child(format!(
                            "{} × {}",
                            view.rows.saturating_sub(usize::from(view.template.header)),
                            view.columns
                        ))
                    },
                );
        }
        if let Some(reader) = self.reading() {
            let format = reader.book.as_ref().map_or("PDF", |b| b.format);
            return status.child(format).child(
                row()
                    .id("note-count")
                    .gap_1()
                    .cursor_pointer()
                    .child(icon(Icon::MessagesSquare, 12.))
                    .child(reader.notes.entries.len().to_string())
                    .on_click(cx.listener(|v, _, w, cx| v.command("annotations", w, cx))),
            );
        }
        if !self.panes.is_empty() {
            let p = self.pane();
            let d = self.current();
            let t = d.buffer.text();
            let pos = p.cursor();
            let n = t.byte_to_line(pos);
            let col = t.byte_to_char(pos) - t.line_to_char(n);
            let lang = if d.log.is_some() {
                self.tr("Log").into()
            } else if matches!(d.analysis, Analysis::Mermaid) {
                "Mermaid".into()
            } else if markdown(&p.path) {
                "Markdown".into()
            } else {
                extension(&p.path)
            };
            status = status
                .when(width >= 360., |s| s.child(lang))
                .when(width >= 460. && d.rich(&p.path), |s| {
                    s.child(self.tr(match (p.mode, d.template()) {
                        (Mode::Live, Some(_)) if d.schema.is_some() => "Trajectory",
                        (Mode::Live, Some(t)) if t.is_table() => "Table",
                        (Mode::Live, Some(_)) => "Structure",
                        _ => p.mode.name(),
                    }))
                })
                .when(width >= 700., |s| {
                    s.child(if d.buffer.crlf { "CRLF" } else { "LF" }).child(
                        if d.readonly && !image(&p.path) {
                            self.tr("Preview")
                        } else {
                            "UTF-8"
                        },
                    )
                })
                .child(
                    row()
                        .id("status-line")
                        .cursor_pointer()
                        .tooltip({
                            let hint = self.hint("line", "Go to line");
                            let theme = self.theme;
                            move |_, cx| cx.new(|_| Tip(hint.clone(), theme)).into()
                        })
                        .child(format!("{}:{}", d.first_line() + n + 1, col + 1))
                        .on_click(cx.listener(|v, _, w, cx| v.command("line", w, cx))),
                );
        }
        status
    }
}
