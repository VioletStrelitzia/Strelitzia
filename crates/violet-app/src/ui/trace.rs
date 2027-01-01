//! A virtual list plus a single wrapped, selectable message. Only the active
//! event has a decoded text buffer. No markup is executed or resolved here.
use super::*;
use crate::trajectory::{Filter, Reader};
use violet_document::data::trajectory::{Event, Role, Timeline};
use violet_editor::Page;

fn badge(role: Role, t: Theme) -> (&'static str, Icon, u32) {
    match role {
        Role::User => ("User", Icon::User, t.function),
        Role::Assistant => ("Assistant", Icon::Sparkles, t.link),
        Role::Call => ("Tool call", Icon::Terminal, t.keyword),
        Role::Result => ("Tool result", Icon::CornerDownRight, t.literal),
        Role::Reasoning => ("Reasoning", Icon::Lightbulb, t.number),
        Role::Error => ("Error", Icon::TriangleAlert, t.accent),
        Role::System => ("System message", Icon::SlidersHorizontal, t.type_name),
        Role::Event => ("Event", Icon::CircleDot, t.faint),
    }
}

impl Violet {
    pub(super) fn trace_panel(&self, i: usize, cx: &Context<Self>) -> Div {
        let p = &self.panes[i];
        let file = &self.docs[&p.path];
        let Some((trace, r)) = file.timeline().zip(p.reader.as_deref()) else {
            return self.data_notice(i, file, cx);
        };
        let Some(item) = trace.events.get(r.index) else {
            return self.data_notice(i, file, cx);
        };
        let narrow = r.narrow;
        let bar = self.trace_controls(i, trace, r, cx);
        let left = self.trace_list(i, file, r, r.len(trace), cx);
        let detail = self.trace_detail(i, item, r, cx);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(bar)
            .when_some(self.trace_hit(i, cx), |d, hit| d.child(hit))
            .child(
                div()
                    .flex()
                    .when(narrow, |d| d.flex_col())
                    .flex_1()
                    .min_h_0()
                    .child(left)
                    .child(detail),
            )
    }

    fn trace_hit(&self, i: usize, cx: &Context<Self>) -> Option<Div> {
        let pane = self.panes.get(i)?;
        let doc = &self.docs[&pane.path];
        let hit = pane.highlight.as_ref()?;
        self.match_number(i)?;
        let text = doc.buffer.text();
        let excerpt = violet_document::data::matched_text(text, 0..text.len_bytes(), hit, false)?;
        let t = self.theme;
        let sample = gpui::StyledText::new(excerpt.text).with_highlights([(
            excerpt.highlight,
            gpui::HighlightStyle {
                color: Some(rgb(t.text).into()),
                background_color: Some(rgb(t.match_current).into()),
                ..Default::default()
            },
        )]);
        Some(
            row()
                .h(px(32.))
                .px_2()
                .gap_2()
                .text_size(px(12.))
                .text_color(rgb(t.muted))
                .child(space().truncate().child(sample))
                .child(
                    action(
                        "trace-source-hit",
                        Icon::CodeXml,
                        self.tr("Show source"),
                        t,
                        false,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if i < v.panes.len() {
                            v.active = i;
                            v.data_key("enter", true, false, cx);
                            cx.notify()
                        }
                    })),
                ),
        )
    }
    fn trace_controls(&self, i: usize, trace: &Timeline, r: &Reader, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let narrow = r.narrow;
        let width = self.pane_width(i);
        let compact = width < 525.;
        let mut bar = row()
            .h(px(40.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.panel))
            .overflow_hidden();
        for (id, filter, label) in [
            ("all", Filter::All, "All events"),
            ("chat", Filter::Chat, "Conversation"),
            ("tools", Filter::Tools, "Tools"),
            ("turns", Filter::Turns, "Turns"),
            ("other", Filter::Other, "Other events"),
            ("errors", Filter::Errors, "Errors"),
        ] {
            if filter == Filter::Turns && trace.turns < 2 {
                continue;
            }
            let selected = filter == r.filter;
            let label = match (compact && !self.chinese(), label) {
                (true, "All events") => "All",
                (true, "Conversation") => "Chat",
                (true, "Other events") => "Other",
                _ => label,
            };
            bar = bar.child(
                row()
                    .id((id, i))
                    .h(px(25.))
                    .px(px(if compact { 4. } else { 8. }))
                    .rounded(px(5.))
                    .cursor_pointer()
                    .when(selected, |d| d.bg(rgb(t.active)).text_color(rgb(t.link)))
                    .when(!selected, |d| {
                        d.hover(move |d| d.bg(rgb(t.hover)))
                            .text_color(rgb(t.muted))
                    })
                    .text_size(px(12.))
                    .child(self.tr(label))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.active = i;
                        v.trace_filter(filter);
                        cx.notify()
                    })),
            );
        }
        let info = if self.chinese() {
            format!(
                "{} 轮   ·   {} 次调用   ·   {} 对结果",
                trace.turns, trace.calls, trace.pairs
            )
        } else {
            format!(
                "{} turns   ·   {} calls   ·   {} paired",
                trace.turns, trace.calls, trace.pairs
            )
        };
        let labels = width >= if self.chinese() { 840. } else { 992. };
        for (id, symbol, command, label) in [
            ("event-search", Icon::Search, "events", "Find messages"),
            (
                "trace-analysis",
                Icon::ChartColumn,
                "trace-summary",
                "Statistics",
            ),
            ("trace-side", Icon::Columns2, "trace-compare", "Compare"),
            (
                "trace-share",
                Icon::FileOutput,
                "trace-redact",
                "Redact copy",
            ),
        ] {
            if narrow && command != "events" {
                continue;
            }
            let hint = self.hint(command, commands::spec(command).unwrap().label);
            let button = if labels {
                row()
                    .id((id, i))
                    .h(px(26.))
                    .px_2()
                    .gap_1()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .hover(move |s| s.bg(rgb(t.hover)).text_color(rgb(t.text)))
                    .child(icon(symbol, 14.))
                    .child(self.tr(label))
                    .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
            } else {
                action(id, symbol, &hint, t, false)
            };
            bar = bar.child(button.on_click(cx.listener(move |v, _, w, cx| {
                v.active = i;
                v.command(command, w, cx);
            })));
        }
        bar = bar.child(space()).when(!narrow, |d| {
            d.child(
                div()
                    .truncate()
                    .px_2()
                    .text_color(rgb(t.faint))
                    .text_size(px(12.))
                    .child(info),
            )
        });
        bar
    }

    fn trace_list(
        &self,
        i: usize,
        file: &FileDoc,
        r: &Reader,
        count: usize,
        cx: &Context<Self>,
    ) -> Div {
        let t = self.theme;
        let narrow = r.narrow;
        let title = file
            .schema
            .as_ref()
            .map(|s| s.title.clone())
            .unwrap_or_default();
        let list = uniform_list(
            ("trace-list", i),
            count,
            cx.processor(move |v, range: Range<usize>, _, cx| {
                let chinese = v.chinese();
                let Some(p) = v.panes.get_mut(i) else {
                    return vec![];
                };
                let file = &v.docs[&p.path];
                let Some((trace, r)) = file.timeline().zip(p.reader.as_deref_mut()) else {
                    return vec![];
                };
                let source = file.buffer.text();
                range
                    .filter_map(|at| {
                        let index = r.event_at(at)?;
                        let e = trace.events.get(index)?;
                        let (role, sym, color) = badge(e.role, t);
                        let active = r.index == index;
                        let (name, label) = r.labels(index, e, source);
                        Some(
                            div()
                                .id(("event", at))
                                .h(px(64.))
                                .w_full()
                                .border_l_2()
                                .border_color(rgb(if active { t.accent } else { t.panel }))
                                .cursor_pointer()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .gap_1()
                                .px_3()
                                .when(active, |d| d.bg(rgb(t.active)))
                                .when(!active, |d| d.hover(move |d| d.bg(rgb(t.hover))))
                                .child(
                                    row()
                                        .gap_2()
                                        .text_size(px(12.))
                                        .text_color(rgb(color))
                                        .child(icon(sym, 14.))
                                        .child(if chinese {
                                            language::chinese(role)
                                        } else {
                                            role
                                        })
                                        .child(
                                            space().truncate().text_color(rgb(t.muted)).child(name),
                                        )
                                        .child(
                                            div()
                                                .text_color(rgb(t.faint))
                                                .child(format!("#{}", index + 1)),
                                        ),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(13.))
                                        .text_color(rgb(t.muted))
                                        .child(label),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                        if i >= v.panes.len() {
                                            return;
                                        }
                                        v.active = i;
                                        v.trace_row(index);
                                        v.context_menu(i, e.position, false, cx)
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                                        v.active = i;
                                        v.focus.focus(w, cx);
                                        v.trace_row(index);
                                        if e.modifiers.control || e.click_count == 2 {
                                            v.data_key("enter", e.modifiers.control, false, cx);
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .collect()
            }),
        )
        .track_scroll(&r.list)
        .flex_1()
        .min_h_0()
        .w_full();
        div()
            .flex()
            .flex_col()
            .min_h_0()
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .when(narrow, |d| d.h(px(158.)).w_full().border_b_1())
            .when(!narrow, |d| {
                d.w(relative(0.32)).max_w(px(360.)).h_full().border_r_1()
            })
            .border_color(rgb(t.line))
            .child(
                row()
                    .h(px(32.))
                    .px_3()
                    .gap_2()
                    .flex_shrink_0()
                    .text_size(px(12.))
                    .text_color(rgb(t.faint))
                    .child(space().truncate().child(title))
                    .child(format!("{} / {count}", r.position() + 1)),
            )
            .child(list)
    }

    fn trace_detail(&self, i: usize, item: &Event, r: &Reader, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let p = &self.panes[i];
        let file = &self.docs[&p.path];
        let text = file.buffer.text();
        let (role, sym, color) = badge(item.role, t);
        let mut head = row()
            .h(px(44.))
            .gap_2()
            .px_3()
            .text_size(px(14.))
            .flex_shrink_0()
            .overflow_hidden()
            .text_color(rgb(color))
            .child(icon(sym, 17.))
            .child(self.tr(role))
            .child(
                space()
                    .truncate()
                    .text_color(rgb(t.text))
                    .child(item.name(text).unwrap_or_default()),
            );
        if let Some(pair) = item.pair {
            head = head.child(
                row()
                    .id(("linked", i))
                    .cursor_pointer()
                    .gap_1()
                    .rounded(px(4.))
                    .bg(rgb(t.raised))
                    .text_color(rgb(t.link))
                    .text_size(px(12.))
                    .h(px(26.))
                    .px_2()
                    .child(icon(Icon::Link, 13.))
                    .child(format!("#{}", pair + 1))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.active = i;
                        v.trace_row(pair as usize);
                        cx.notify()
                    })),
            );
        }
        for (label, symbol, key, ctrl) in [
            ("Copy value", Icon::Copy, "c", true),
            ("Show source", Icon::CodeXml, "enter", true),
            ("Edit message", Icon::PencilLine, "enter", false),
        ] {
            if !ctrl && (file.readonly || p.mode == Mode::Reading || r.truncated) {
                continue;
            }
            let tip = self.data_hint(label, key, ctrl);
            let button = if self.pane_width(i) >= if r.narrow { 540. } else { 980. } {
                row()
                    .id((label, i))
                    .cursor_pointer()
                    .h(px(27.))
                    .px_2()
                    .gap_1()
                    .rounded(px(4.))
                    .text_size(px(12.))
                    .text_color(rgb(if !ctrl { t.link } else { t.muted }))
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(icon(symbol, 14.))
                    .child(self.tr(if key == "c" {
                        "Copy"
                    } else if ctrl {
                        "Source"
                    } else {
                        "Edit message"
                    }))
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
            } else {
                action(label, symbol, &tip, t, false)
            };
            head = head.child(button.on_click(cx.listener(move |v, _, _, cx| {
                v.active = i;
                v.data_key(key, ctrl, false, cx);
                cx.notify()
            })));
        }
        let mut meta = vec![format!("#{}", r.index + 1)];
        if item.turn > 0 {
            meta.push(if self.chinese() {
                format!("第 {} 轮", item.turn)
            } else {
                format!("Turn {}", item.turn)
            })
        }
        if let Some(time) = item.time(text) {
            meta.push(time)
        }
        if let Some(id) = item.id(text) {
            meta.push(id)
        }
        let mut detail = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(head)
            .child(
                div()
                    .truncate()
                    .px_3()
                    .pb_2()
                    .text_size(px(12.))
                    .text_color(rgb(t.faint))
                    .child(meta.join("   ·   ")),
            );
        if r.truncated {
            let bytes = item.range().len();
            let note = if self.chinese() {
                format!("预览 · 原始字段 {:.1} KiB · 查看源码", bytes as f64 / 1024.)
            } else {
                format!(
                    "Preview · {:.1} KiB field · Open source",
                    bytes as f64 / 1024.
                )
            };
            detail = detail.child(
                div()
                    .id(("trace-source", i))
                    .cursor_pointer()
                    .px_3()
                    .py_1()
                    .text_size(px(13.))
                    .text_color(rgb(t.link))
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.active = i;
                        v.data_key("enter", true, false, cx);
                        cx.notify()
                    }))
                    .child(note),
            );
        }
        detail
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                    v.context_menu(i, e.position, false, cx)
                }),
            )
            .child(self.message_canvas(Some(i), cx))
    }

    fn message_canvas(&self, reading: Option<usize>, cx: &Context<Self>) -> Div {
        let entity = cx.entity();
        let focus = self.focus.clone();
        let area = canvas(
            |_, _, _| (),
            move |bounds, _, w, cx| {
                if reading.is_none() {
                    w.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx)
                }
                entity.update(cx, |v, cx| {
                    let (body, text, selection, revision, marked, mode) = if let Some(i) = reading {
                        let Some(p) = v.panes.get_mut(i) else { return };
                        let Some(r) = &mut p.reader else { return };
                        let file = &v.docs[&p.path];
                        let code = file
                            .timeline()
                            .and_then(|t| t.events.get(r.index))
                            .is_some_and(|e| {
                                matches!(
                                    e.role,
                                    Role::Call | Role::Result | Role::Error | Role::Event
                                )
                            });
                        (
                            &mut r.body,
                            &r.text,
                            r.selection,
                            0,
                            None,
                            if code { Mode::Source } else { Mode::Reading },
                        )
                    } else {
                        let Some(p) = &mut v.palette else { return };
                        let Some(body) = &mut p.message else { return };
                        let f = &p.fields[0];
                        let (text, sel) = v
                            .ime
                            .as_ref()
                            .map_or((f.text(), p.sel[0]), |m| (&m.rope, m.selection));
                        (
                            body.as_mut(),
                            text,
                            sel,
                            f.revision(),
                            v.ime.as_ref().map(|m| m.marked.clone()),
                            Mode::Source,
                        )
                    };
                    let cfg = Page {
                        annotations: &[],
                        first_line: 0,
                        revision,
                        parsed: 0,
                        text,
                        doc: &body.plain,
                        pending: &body.pending,
                        mode,
                        path: Path::new("message.txt"),
                        selections: std::slice::from_ref(&selection),
                        selecting: false,
                        focus: reading.is_none(),
                        theme: v.theme,
                        fonts: &v.fonts,
                        marked,
                        highlight: None,
                    };
                    // A trace is inert. Discard media requests from Markdown
                    // instead of forwarding them to workspace I/O or renderers.
                    body.view
                        .paint(bounds, cfg, &mut MediaCache::default(), w, cx);
                    if let Some(i) = reading
                        && tracing::enabled!(tracing::Level::INFO)
                    {
                        let rows = v.docs[&v.panes[i].path]
                            .timeline()
                            .map_or(0, |t| t.events.len());
                        let event = v.panes[i].reader.as_ref().map_or(0, |r| r.index + 1);
                        tracing::info!(rows, event, "trajectory viewport");
                        if v.first_paint {
                            v.first_paint = false;
                            tracing::info!(
                                elapsed_ms = v.start.elapsed().as_millis(),
                                "first document paint"
                            );
                        }
                    }
                })
            },
        )
        .size_full();
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .cursor_text()
            .border_t_1()
            .border_color(rgb(self.theme.line))
            .on_scroll(cx.listener(move |v, e: &ScrollEvent, _, cx| {
                let mut delta = e.delta.pixel_delta(px(28.));
                if e.modifiers.shift && delta.x == px(0.) {
                    delta = point(delta.y, px(0.));
                }
                if let Some(i) = reading {
                    if let Some(r) = v.panes.get_mut(i).and_then(|p| p.reader.as_mut()) {
                        r.body.view.scroll_at(e.position, delta)
                    }
                } else if let Some(body) = v.palette.as_mut().and_then(|p| p.message.as_mut()) {
                    body.view.scroll_at(e.position, delta)
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &gpui::MouseDownEvent, w, cx| {
                    v.focus.focus(w, cx);
                    if let Some(i) = reading {
                        v.active = i;
                        if let Some(reader) = v.panes.get_mut(i).and_then(|p| p.reader.as_mut()) {
                            if let Some(d) = reader.body.view.press_scrollbar(e.position) {
                                v.drag = Some(Drag::TraceScroll(i, d))
                            } else if let Some(at) = reader.body.view.hit(e.position) {
                                reader.selection = Selection::at(boundary(&reader.text, at));
                                v.drag = Some(Drag::Trace(i))
                            }
                        }
                    } else if let Some(p) = &mut v.palette
                        && let Some(body) = &mut p.message
                    {
                        if let Some(d) = body.view.press_scrollbar(e.position) {
                            v.drag = Some(Drag::MessageScroll(d))
                        } else if let Some(at) = body.view.hit(e.position) {
                            p.sel[0] = Selection::at(boundary(p.fields[0].text(), at));
                            v.drag = Some(Drag::Message)
                        }
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(area)
    }

    pub(super) fn message_input(&self, width: f32, height: f32, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let p = self.palette.as_ref().unwrap();
        let note = &p.note;
        let annotation = p.annotation.as_deref();
        let label = if note.is_empty() {
            "Ctrl+Enter applies changes · Esc cancels"
        } else {
            note
        };
        div()
            .flex()
            .flex_col()
            .w(px((width - 52.).clamp(
                270.,
                if annotation.is_some() { 560. } else { 840. },
            )))
            .h(px((height * 0.72).clamp(
                160.,
                if annotation.is_some() { 300. } else { 580. },
            )))
            .rounded(px(9.))
            .bg(rgb(t.paper))
            .shadow_lg()
            .border_1()
            .border_color(rgb(t.line))
            .overflow_hidden()
            .child(
                row()
                    .px_3()
                    .h(px(42.))
                    .gap_2()
                    .flex_shrink_0()
                    .child(icon(Icon::PencilLine, 15.))
                    .child(space().truncate().child(self.tr(if annotation.is_some() {
                        "Comment"
                    } else {
                        "Edit message"
                    })))
                    .child(
                        action("cancel-message", Icon::X, self.tr("Cancel"), t, false)
                            .on_click(cx.listener(|v, _, _, cx| v.cancel_value(cx))),
                    ),
            )
            .when_some(annotation, |d, draft| {
                d.child(
                    div()
                        .mx_3()
                        .p_2()
                        .text_color(rgb(t.muted))
                        .text_size(px(13.))
                        .bg(rgb(t.panel))
                        .border_l_2()
                        .border_color(rgb(draft.note.tint()))
                        .truncate()
                        .child(if draft.note.quote.is_empty() {
                            self.tr("Page note").to_owned()
                        } else {
                            draft.note.quote.replace('\n', " ")
                        }),
                )
            })
            .child(self.message_canvas(None, cx))
            .child(
                row()
                    .h(px(46.))
                    .px_3()
                    .gap_2()
                    .flex_shrink_0()
                    .bg(rgb(t.panel))
                    .text_size(px(12.))
                    .child(
                        space()
                            .truncate()
                            .text_color(rgb(if note.is_empty() { t.muted } else { t.link }))
                            .child(self.tr(label).to_owned()),
                    )
                    .child(
                        row()
                            .id("apply-message")
                            .cursor_pointer()
                            .h(px(30.))
                            .px_3()
                            .bg(rgb(t.active))
                            .rounded(px(5.))
                            .text_color(rgb(t.link))
                            .child(self.tr(if annotation.is_some() {
                                "Save"
                            } else {
                                "Apply"
                            }))
                            .on_click(cx.listener(|v, _, w, cx| v.choose(false, w, cx))),
                    ),
            )
    }
}

impl Violet {
    pub(super) fn trace_preview(&self) -> Div {
        let Some((path, items)) = &self.first_trace else {
            return div();
        };
        let t = self.theme;
        div()
            .flex()
            .flex_col()
            .p_4()
            .gap_2()
            .size_full()
            .overflow_hidden()
            .child(
                row()
                    .gap_2()
                    .text_color(rgb(t.link))
                    .child(icon(Icon::Route, 16.))
                    .child(filename(path))
                    .child(if self.chinese() {
                        "只读预览 · 正在建立完整索引…"
                    } else {
                        "Read-only preview · indexing…"
                    }),
            )
            .children(items.iter().map(|s| {
                div()
                    .text_size(px(14.))
                    .h(px(32.))
                    .truncate()
                    .text_color(rgb(t.muted))
                    .child(s.clone())
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    |_, _, _, _| tracing::info!("previewed trajectory prefix"),
                )
                .absolute()
                .size(px(1.)),
            )
    }
}
