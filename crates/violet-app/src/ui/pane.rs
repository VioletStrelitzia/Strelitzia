//! Each pane mounts either a text canvas or a structured view over the same buffer.
use super::*;
use violet_editor::Page;

impl Violet {
    pub(super) fn pane_width(&self, i: usize) -> f32 {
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
    fn pane_header(&self, i: usize, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let pane = &self.panes[i];
        let d = &self.docs[&pane.path];
        let path = &pane.path;
        let title = self
            .roots
            .iter()
            .find_map(|r| path.strip_prefix(r).ok())
            .map_or_else(
                || self.tab_title(path),
                |p| p.display().to_string().replace('/', "  /  "),
            );
        let title = if let Some(host) = ws::host(path) {
            format!("{host}  /  {title}")
        } else {
            title
        };
        let active = i == self.active;
        let mut head = row()
            .h(px(34.))
            .flex_shrink_0()
            .px_3()
            .text_size(px(12.))
            .gap_1()
            .text_color(rgb(t.faint))
            .child(space().truncate().child(title));
        if path.is_absolute() && ws::archive_name(path).is_some() {
            head = head.child(if self.chinese() {
                "压缩轨迹 · 另存为 JSONL"
            } else {
                "Archive · Save as JSONL"
            });
        }
        if active && pane.mode == Mode::Source {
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
        if let Some(template) = d.template() {
            head = self.data_header(head, i, template, cx);
        } else if active && d.supports_traces() {
            head = head.child(self.tool("trajectory", Icon::Route, false, cx));
        } else if active && d.rich(path) {
            head = head
                .child(self.tool("width", Icon::AlignLeft, false, cx))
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
        } else if active && d.conflict {
            head = head.child(self.tool("save", Icon::Save, true, cx));
        }
        head
    }

    // hygiene: allow-long(reason="The GPUI canvas, input handler and scroll hitbox must use the same pane and clipping bounds.")
    pub(super) fn pane_ui(&self, i: usize, cx: &Context<Self>) -> Div {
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
                        first_line: doc.first_line(),
                        revision: doc.buffer.revision(),
                        parsed: doc.parsed,
                        text,
                        doc: &doc.doc,
                        pending: composed.as_ref().unwrap_or(&doc.pending),
                        mode: pane.mode,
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
                        let local = v.find.ranges(doc.version());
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
                    }
                    if receive
                        && let Some(ime) = &mut v.ime
                        && !ime.painted
                    {
                        ime.painted = true;
                        w.invalidate_character_coordinates();
                    }
                    if let Some(started) = started {
                        tracing::info!(
                            shaped = pane.view.shaped,
                            grids = pane.view.measured,
                            paint_us = started.elapsed().as_micros(),
                            composing = receive && v.ime.is_some(),
                            "viewport"
                        );
                    }
                    if !structured {
                        v.submit_media();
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
        if structured && d.doc.snapshot().is_none() {
            return pane_frame.child(self.data_notice(i, d, cx));
        }
        if structured && d.schema.is_some() {
            return pane_frame.child(self.trace_panel(i, cx));
        }
        let pane_frame = pane_frame.child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .when(!structured, |d| d.cursor_text())
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, e, w, cx| v.down(i, e, w, cx)),
                )
                .on_scroll(cx.listener(move |v, e: &ScrollEvent, _, cx| {
                    let mut delta = e.delta.pixel_delta(px(28.));
                    if e.modifiers.shift && delta.x == px(0.) {
                        delta = point(delta.y, px(0.));
                    }
                    v.panes[i].view.scroll(delta);
                    if delta.y != px(0.) {
                        v.page_scroll(i, delta.y < px(0.));
                    }
                    if let Some(cache) = &v.chrome
                        && v.docs[&v.panes[i].path].pages.is_none()
                    {
                        cache.scrolled(cx);
                    } else {
                        cx.notify();
                    }
                }))
                .child(area),
        );
        pane_frame.when(structured && !self.zen, |pane| {
            pane.child(self.data_bar(i, cx))
        })
    }
}
