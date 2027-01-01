//! Each pane mounts either a text canvas or a structured view over the same buffer.
use super::*;
use violet_editor::Page;

impl Violet {
    pub(crate) fn pane_width(&self, i: usize) -> f32 {
        let w = self.docks.frame.center;
        if self.panes.len() > 1 {
            (w - workbench::DIVIDER) * if i == 0 { self.split } else { 1. - self.split }
        } else {
            w
        }
    }
    pub(super) fn mode_button(
        &self,
        id: &'static str,
        sym: Icon,
        label: &'static str,
        on: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme;
        let width = self.pane_width(self.active);
        let key = match id {
            "source" | "data" | "live" => "edit",
            "trace-view" => "trajectory",
            other => other,
        };
        let tip = self.hint(key, label);
        row()
            .id(id)
            .h(px(25.))
            .px(px(if width > 450. { 8. } else { 5. }))
            .rounded(px(4.))
            .gap_1()
            .flex_shrink_0()
            .text_size(px(12.))
            .cursor_pointer()
            .text_color(rgb(if on { t.link } else { t.muted }))
            .when(on, |d| d.bg(rgb(t.active)))
            .when(!on, |d| {
                d.hover(move |d| d.bg(rgb(t.hover)).text_color(rgb(t.text)))
            })
            .when(width > 580. || width < 390., |d| d.child(icon(sym, 14.)))
            .when(width >= 390., |d| d.child(self.tr(label)))
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
            .on_click(cx.listener(move |v, _, w, cx| {
                if !on {
                    v.command(id, w, cx)
                }
            }))
    }
    fn document_tools(
        &self,
        mut head: Div,
        d: &FileDoc,
        path: &Path,
        width: f32,
        cx: &Context<Self>,
    ) -> Div {
        if let Some(reader) = d.reading.as_ref()
            && let Some(book) = reader.book.as_ref()
        {
            if width > 430. {
                head = head.child(if width > 830. {
                    self.text_tool(
                        "outline",
                        "Table of contents",
                        Icon::ListTree,
                        self.docks.outline && !self.notes_open(),
                        cx,
                    )
                } else {
                    self.tool(
                        "outline",
                        Icon::ListTree,
                        self.docks.outline && !self.notes_open(),
                        cx,
                    )
                });
            }
            if width > 390. {
                head = head.child(self.tool("book-find", Icon::Search, false, cx));
            }
            if width > 520. {
                head = head.child(self.tool("book-width", Icon::AlignLeft, false, cx));
            }
            if book.sections() > 1 {
                head = head
                    .child(self.tool("book-prev", Icon::ChevronLeft, false, cx))
                    .child(self.unit_button(reader.unit + 1, book.sections(), reader.busy(), cx))
                    .child(self.tool("book-next", Icon::ChevronRight, false, cx));
            }
            head = self.annotation_tools(
                head,
                width > if self.chinese() { 710. } else { 830. },
                width > 475.,
                cx,
            );
        }
        if width > 365. && !image(path) && d.reading.is_none() {
            head = head.child(self.tool("find", Icon::Search, false, cx));
        }
        if self.runner().is_some() {
            let (id, label, symbol) = if self.running() {
                ("stop-run", "Stop", Icon::Square)
            } else {
                ("run-file", "Run", Icon::Play)
            };
            head = head.child(if width > 440. {
                self.text_tool(id, label, symbol, self.running(), cx)
            } else {
                self.tool(id, symbol, self.running(), cx)
            });
        }
        head
    }
    fn pane_header(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let pane = &self.panes[i];
        let d = &self.docs[&pane.path];
        let path = &pane.path;
        let title = d
            .reading
            .as_ref()
            .and_then(|r| r.book.as_ref())
            .map(|b| b.title.clone())
            .unwrap_or_else(|| self.relative_title(path, true));
        let active = i == self.active;
        let width = self.pane_width(i);
        let split = self.panes.len() == 2;
        let show_tools = active && width > 365.;
        let real = !untitled(path) && !compare::virtual_file(path) && !log_view::is_log(path);
        let where_is = if real {
            format!(
                "{}\n{}",
                ws::display_path(path),
                self.tr(if active {
                    "Reveal in file tree"
                } else {
                    "Activate pane"
                })
            )
        } else {
            title.clone()
        };
        let mut head = row()
            .h(px(34.))
            .flex_shrink_0()
            .px(px(if width >= 420. { 10. } else { 5. }))
            .when(split, |s| {
                s.border_t_1()
                    .border_color(rgb(if active { t.link } else { t.line }))
            })
            .text_size(px(12.))
            .gap_1()
            .text_color(rgb(t.faint))
            .child(
                space()
                    .id(("pane-path", i))
                    .truncate()
                    .child(title)
                    .when(real || !active, |s| {
                        s.cursor_pointer().hover(move |s| s.text_color(rgb(t.link)))
                    })
                    .tooltip(move |_, cx| cx.new(|_| Tip(where_is.clone(), t)).into())
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if i >= v.panes.len() {
                            return;
                        }
                        v.dismiss();
                        v.active = i;
                        v.focus.focus(w, cx);
                        if active && real {
                            v.reveal_tab(v.pane().path.clone())
                        }
                        cx.notify()
                    })),
            );
        if active {
            head = self.document_tools(head, d, path, width, cx);
        }
        if width > 680. && path.is_absolute() && ws::archive_name(path).is_some() {
            head = head.child(if self.chinese() {
                "压缩轨迹 · 另存为 JSONL"
            } else {
                "Archive · Save as JSONL"
            });
        }
        if show_tools && pane.mode == Mode::Source {
            if d.language().is_some() && d.can_parse() {
                if d.parsed_source() && d.doc.syntax_problem().is_some() {
                    head = head.child(self.tool("syntax", Icon::TriangleAlert, false, cx));
                }
                // Keep the last outline button in place while typing. The
                // symbols command itself still requires a current parse.
                if !d.doc.outline.is_empty() {
                    head = head.child(self.tool("symbols", Icon::Braces, false, cx));
                }
            }
            head = head.child(self.tool("wrap", Icon::WrapText, pane.view.wrap, cx));
        }
        if let Some(mount) = d.workbook.as_deref() {
            head = self.sheet_header(head, i, mount, cx);
        } else if let Some(template) = d.template() {
            head = self.data_header(head, i, template, cx);
        } else if active && d.supports_traces() {
            head = head.child(self.tool("trajectory", Icon::Route, false, cx));
        } else if active && d.rich(path) {
            head = head
                .when(show_tools, |s| {
                    s.child(self.tool("width", Icon::AlignLeft, false, cx))
                })
                .child(self.mode_button(
                    "source",
                    Icon::CodeXml,
                    "Source",
                    pane.mode == Mode::Source,
                    cx,
                ));
            if !matches!(d.analysis, Analysis::Mermaid) {
                head = head.child(self.mode_button(
                    "live",
                    Icon::PencilLine,
                    "Edit",
                    pane.mode == Mode::Live,
                    cx,
                ));
            }
            head = head.child(self.mode_button(
                "read",
                Icon::BookOpen,
                "Reading",
                pane.mode == Mode::Reading,
                cx,
            ));
        }
        if active && path.is_absolute() && tex::is_tex(path) {
            head = head.child(self.tool("typeset", Icon::Play, self.showing_pdf(path), cx));
            if self.showing_pdf(path) {
                head = head.child(self.tool("sync-pdf", Icon::Locate, false, cx))
            }
        }
        if let Some(log) = &d.log {
            head = head
                .child(ws::host(&log.source).unwrap_or(self.tr("Local")).to_owned())
                .child(format!("{} B", d.len));
            if log.paused {
                head = head.child(self.tr("Paused"));
            } else if log.error.is_some() {
                head = head.child(self.tr("Unavailable · retrying"));
            }
            if active {
                head = head.child(self.tool(
                    "pause-log",
                    if log.paused { Icon::Play } else { Icon::Pause },
                    log.paused,
                    cx,
                ));
            }
        } else if d.pages.is_some() && active {
            head = head
                .child(format!(
                    "{} / {} MiB",
                    d.offset / ws::PAGE + 1,
                    d.len.div_ceil(ws::PAGE)
                ))
                .child(self.tool("prev-page", Icon::ChevronLeft, false, cx))
                .child(self.tool("next-page", Icon::ChevronRight, false, cx));
        }
        if active && d.pages.is_some() && d.conflict {
            head = head.child(self.tool("reload-pages", Icon::RefreshCw, true, cx));
        }
        if active && !image(path) && d.log.is_none() && d.pages.is_none() && d.reading.is_none() {
            head = head.child(
                action(
                    "editor-actions",
                    Icon::Ellipsis,
                    &self.hint("document-menu", "Document actions"),
                    t,
                    false,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        v.context_menu(i, e.position, false, cx);
                    }),
                ),
            )
        }
        if split {
            head = head.child(
                action(
                    if i == 0 { "close-left" } else { "close-right" },
                    Icon::X,
                    self.tr("Close this pane and keep its tabs"),
                    t,
                    false,
                )
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.close_pane(i);
                    cx.notify()
                })),
            )
        }
        head
    }

    // hygiene: allow-long(reason="The GPUI canvas, input handler and scroll hitbox must use the same pane and clipping bounds.")
    pub(super) fn pane_ui(&self, i: usize, cx: &Context<Self>) -> Div {
        if tex::is_pdf(&self.panes[i].path) && self.showing_pdf(&self.panes[i].path) {
            return self.pdf_pane(true, i, cx);
        }
        let t = self.theme;
        let pane = &self.panes[i];
        let d = &self.docs[&pane.path];
        let active = i == self.active;
        let chinese = self.chinese();
        let structured = d.template().is_some() && pane.mode != Mode::Source;
        let entity = cx.entity();
        let focus = self.focus.clone();
        let receive = active
            && self.palette.is_none()
            && self.dialog.is_none()
            && self.popup.is_none()
            && self.remote.attempt.is_none()
            && self.settings.row.is_none()
            && self.enlarged.is_none();
        let area = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                if receive && !structured {
                    w.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
                }
                entity.update(cx, |v, cx| {
                    if i >= v.panes.len() {
                        return;
                    }
                    let peer = v.peer_highlight(i);
                    let review_hit = structured && i == v.active && v.review_position().is_some();
                    let pane = &mut v.panes[i];
                    let doc = &v.docs[&pane.path];
                    let ime = if receive { v.ime.as_ref() } else { None };
                    let text = ime.map_or(doc.buffer.text(), |m| &m.rope);
                    let peer_caret = peer.as_ref().map(|r| Selection::at(r.start));
                    let selections = if let Some(caret) = &peer_caret {
                        std::slice::from_ref(caret)
                    } else {
                        ime.map_or(pane.sel.as_slice(), |m| std::slice::from_ref(&m.selection))
                    };
                    let composed = ime.map(|m| {
                        let mut pending = doc.pending.clone();
                        pending.record(
                            text,
                            doc.lines,
                            &[Change {
                                range: m.replace.clone(),
                                inserted: m.marked.len(),
                            }],
                        );
                        pending
                    });
                    pane.view.diff =
                        doc.comparison
                            .as_ref()
                            .map(|c| c.colors.clone())
                            .or_else(|| {
                                v.navigation
                                    .gutter
                                    .as_ref()
                                    .filter(|g| {
                                        ime.is_none()
                                            && g.version == doc.version()
                                            && g.path == pane.path
                                            && !doc.conflict
                                            && !doc.unsaved()
                                    })
                                    .map(|g| g.colors.clone())
                            });
                    let page = Page {
                        annotations: doc.reading.as_ref().map_or(&[], |r| r.marks.as_slice()),
                        first_line: doc.first_line(),
                        revision: doc.buffer.revision(),
                        parsed: doc.parsed,
                        text,
                        doc: &doc.doc,
                        pending: composed.as_ref().unwrap_or(&doc.pending),
                        mode: if doc.parsed == 0 && matches!(doc.analysis, Analysis::Markdown) {
                            Mode::Source
                        } else {
                            pane.mode
                        },
                        path: &pane.path,
                        selections,
                        selecting: matches!(v.drag, Some(Drag::Select(index)) if index == i),
                        focus: receive,
                        theme: t,
                        fonts: &v.fonts,
                        marked: ime.map(|m| m.marked.clone()),
                        highlight: peer.or_else(|| pane.highlight.clone()),
                    };
                    let started = tracing::enabled!(tracing::Level::INFO).then(Instant::now);
                    if structured {
                        let Some(snapshot) = doc.doc.snapshot() else {
                            return;
                        };
                        let model = &snapshot.model;
                        let page = Page {
                            text: &snapshot.source,
                            highlight: doc.model().and(page.highlight),
                            ..page
                        };
                        let group = if review_hit {
                            v.review.group_hits()
                        } else {
                            &[]
                        };
                        let local = if pane.highlight.is_some()
                            || v.palette.as_ref().is_some_and(|p| p.kind.is_find())
                        {
                            v.find.ranges(doc.version())
                        } else {
                            &[]
                        };
                        let related = |field: &Range<usize>| {
                            if !group.is_empty() {
                                let ix =
                                    group.partition_point(|h| h.location.range.end <= field.start);
                                group.get(ix).map(|h| h.location.range.clone())
                            } else {
                                let ix = local.partition_point(|r| r.end <= field.start);
                                local.get(ix).cloned()
                            }
                        };
                        let view = violet_editor::DataView {
                            model,
                            chinese,
                            related: &related,
                            corner: pane.cell_anchor,
                        };
                        pane.view.paint_data(bounds, &page, view, w, cx);
                        if let Some(started) = started {
                            tracing::info!(
                                rows = model.rows(),
                                labels = pane.view.shaped,
                                paint_us = started.elapsed().as_micros(),
                                "data viewport"
                            );
                        }
                    } else {
                        pane.view.paint(bounds, page, &mut v.cache, w, cx);
                        if !pane.probes.is_empty() {
                            let painted = Instant::now();
                            for (kind, t) in pane.probes.drain(..) {
                                tracing::info!(
                                    kind,
                                    delta_us = painted.saturating_duration_since(t).as_micros(),
                                    "editor response"
                                );
                            }
                        }
                        if let Some(reader) = &doc.reading {
                            reader.paint_images(&pane.view, w);
                        }
                    }
                    // An external candidate panel can be the whole composition.
                    // In that case there is no marked text to trigger an update.
                    if receive && !structured {
                        let first_preedit = v
                            .ime
                            .as_mut()
                            .is_some_and(|ime| !std::mem::replace(&mut ime.painted, true));
                        let caret = pane.view.caret;
                        if first_preedit
                            || (v.ime.is_none() && caret.is_some() && v.ime_anchor != caret)
                        {
                            w.invalidate_character_coordinates();
                        }
                        // During composition XIM anchors at the marked span. The
                        // committed word can have exactly the same advance.
                        v.ime_anchor = if v.ime.is_some() { None } else { caret };
                    }
                    if let Some(started) = started {
                        tracing::info!(
                            shaped = pane.view.shaped,
                            grids = pane.view.measured,
                            paint_us = started.elapsed().as_micros(),
                            composing = receive && v.ime.is_some(),
                            layout_us = pane.view.layout_time().as_micros(),
                            work_projections = pane.view.projected_rows(),
                            "viewport"
                        );
                    }
                    if !structured {
                        v.submit_media();
                        v.demand_markdown(i);
                    }
                    if v.first_paint {
                        tracing::info!(
                            elapsed_ms = v.start.elapsed().as_millis(),
                            "first document paint"
                        );
                        v.first_paint = false;
                        if receive && tracing::enabled!(tracing::Level::INFO) {
                            let editor = cx.weak_entity();
                            w.defer(cx, move |window, cx| {
                                let Some(editor) = editor.upgrade() else {
                                    return;
                                };
                                let app = editor.read(cx);
                                if app.writable()
                                    && app.focus.is_focused(window)
                                    && app.dialog.is_none()
                                    && app.settings.row.is_none()
                                    && app.palette.is_none()
                                {
                                    tracing::info!(
                                        elapsed_ms = app.start.elapsed().as_millis(),
                                        "editor ready"
                                    );
                                }
                            });
                        }
                    }
                });
            },
        )
        .size_full();
        let pane_frame = div()
            .flex()
            .flex_col()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .when(i == 0 && self.panes.len() > 1, |d| {
                d.w(relative(self.split))
            })
            .when(i > 0 || self.panes.len() == 1, |d| d.flex_1())
            .when(!self.zen, |d| d.child(self.pane_header(i, cx)));
        let with_results =
            |pane: Div| pane.when(!self.zen && active, |d| d.children(self.find_strip(i, cx)));
        if structured && d.doc.snapshot().is_none() {
            return with_results(pane_frame.child(self.data_notice(i, d, cx)));
        }
        if structured && d.schema.is_some() {
            return with_results(pane_frame.child(self.trace_panel(i, cx)));
        }
        let pane_frame = pane_frame.child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .when(!structured, |d| d.cursor_text())
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                        v.context_menu(i, e.position, true, cx)
                    }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e, w, cx| v.down(i, e, w, cx)),
                )
                .on_scroll(cx.listener(move |v, e: &ScrollEvent, _, cx| {
                    v.panes[i].probe("scroll");
                    let started = Pane::probe_start();
                    let mut delta = e.delta.pixel_delta(px(28.));
                    if e.modifiers.shift && delta.x == px(0.) {
                        delta = point(delta.y, px(0.));
                    }
                    if v.book_wheel(i, delta.y) {
                        cx.notify();
                        return;
                    }
                    v.panes[i].view.scroll_at(e.position, delta);
                    if delta.y != px(0.) {
                        v.page_scroll(i, delta.y < px(0.));
                    }
                    if let Some(cache) = &v.chrome
                        && v.docs[&v.panes[i].path].pages.is_none()
                    {
                        if v.docks.outline && v.docs[&v.panes[i].path].reading.is_some() {
                            cache.editor_changed(true, cx);
                        } else {
                            cache.scrolled(cx);
                        }
                    } else {
                        cx.notify();
                    }
                    if let Some(started) = started {
                        tracing::info!(
                            handler_us = started.elapsed().as_micros(),
                            "scroll handled"
                        );
                    }
                }))
                .child(area),
        );
        with_results(pane_frame).when(structured && !self.zen, |pane| {
            pane.child(self.data_bar(i, cx))
        })
    }
}
