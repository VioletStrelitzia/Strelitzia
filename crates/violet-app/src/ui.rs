use super::*;
use commands::{COMMANDS, Choice, Kind};
use gpui::{
    AnyElement, ContentMask, Div, ElementInputHandler, FontWeight, MouseButton, ScrollEvent,
    SharedString, Stateful, TextAlign, canvas, div, fill, point, relative, rgb, rgba, uniform_list,
};
use lucide_icons::Icon;
use tree_actions::{Item, Menu};
use violet_document::Ink;
mod chrome;
mod frame;
mod menu;
pub(super) use menu::Popup;
mod enlarged;
pub(super) use chrome::Chrome;
use chrome::Slot;
mod history;
mod memory;
mod modules_panel;
mod outline;
mod overlay;
mod pane;
mod preferences;
mod remote;
mod review_panel;
mod sidebar;
mod structured;
mod tab_strip;
mod trace;
pub(super) use enlarged::Enlarged;
pub(crate) use tab_strip::TabStrip;

fn row() -> Div {
    div().flex().flex_row().items_center()
}
fn space() -> Div {
    div().flex_1().min_w_0()
}
fn icon(i: Icon, sz: f32) -> Div {
    div()
        .font_family("lucide")
        .text_size(px(sz))
        .line_height(px(sz + 2.))
        .flex_shrink_0()
        .child(char::from(i).to_string())
}
fn file_icon(p: &Path) -> Icon {
    if markdown(p) {
        Icon::FileText
    } else if image(p) {
        Icon::Image
    } else {
        match extension(p).as_str() {
            "json" | "jsonc" | "jsonl" | "ndjson" | "toml" | "yaml" | "yml" => Icon::Braces,
            "csv" | "tsv" | "tab" => Icon::Table2,
            "mmd" | "mermaid" => Icon::Workflow,
            "sh" => Icon::FileTerminal,
            "rs" | "py" | "c" | "cpp" | "cc" | "h" | "hpp" => Icon::FileCode,
            _ => Icon::File,
        }
    }
}
struct Tip(String, Theme);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .text_size(px(12.))
            .rounded(px(5.))
            .bg(rgb(self.1.raised))
            .text_color(rgb(self.1.text))
            .border_1()
            .border_color(rgb(self.1.line))
            .px_2()
            .py_1()
            .shadow_sm()
            .child(self.0.clone())
    }
}
fn action(id: &'static str, i: Icon, label: &str, t: Theme, on: bool) -> Stateful<Div> {
    let title = label.to_owned();
    row()
        .id(id)
        .size(px(28.))
        .flex_shrink_0()
        .justify_center()
        .rounded(px(5.))
        .cursor_pointer()
        .text_color(rgb(if on { t.link } else { t.muted }))
        .when(on, |d| d.bg(rgb(t.active)))
        .hover(move |d| d.bg(rgb(t.hover)).text_color(rgb(t.text)))
        .tooltip(move |_, cx| cx.new(|_| Tip(title.clone(), t)).into())
        .child(icon(i, 16.))
}
impl Violet {
    fn tab_title(&self, path: &Path) -> String {
        if self.chinese() && untitled(path) {
            return filename(path).replacen("Untitled", "未命名", 1);
        }
        filename(path)
    }

    pub(super) fn tool(
        &self,
        id: &'static str,
        i: Icon,
        on: bool,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let label = commands::spec(id).map_or(id, |c| c.label);
        action(id, i, &self.hint(id, label), self.theme, on)
            .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx)))
    }
    fn status(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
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
                .max_w(px(200.))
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
                .child(div().truncate().child(label))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
                .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx))),
        );
        if let Some(repo) = path.and_then(|p| self.repo(p)) {
            status = status.child(
                row()
                    .id("branch")
                    .gap_1()
                    .max_w(px(240.))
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
                    .when(!repo.files().is_empty(), |d| {
                        d.child(if self.chinese() {
                            format!("  {} 项更改", repo.files().len())
                        } else {
                            format!("  {} changed", repo.files().len())
                        })
                    }),
            );
        }
        if let Some(d) = self.panes.get(self.active).map(|p| &self.docs[&p.path]) {
            let (status_text, color) = if d.conflict {
                ("Conflict", t.error)
            } else if d.save.is_some() {
                ("Saving…", t.focus)
            } else if d.unsaved() {
                ("Unsaved", t.warning)
            } else if d.readonly {
                ("Read only", t.faint)
            } else {
                ("Saved", t.faint)
            };
            let hint = self.hint("save", "Save");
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
                        } else if d.readonly {
                            Icon::Lock
                        } else {
                            Icon::Check
                        },
                        12.,
                    ))
                    .child(self.tr(status_text))
                    .when(!d.readonly, |s| {
                        s.cursor_pointer()
                            .hover(move |d| d.text_color(rgb(t.link)))
                            .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                            .on_click(cx.listener(|v, _, w, cx| {
                                if !v.panes.is_empty()
                                    && (v.current().unsaved() || v.current().conflict)
                                {
                                    v.command("save", w, cx)
                                }
                            }))
                    }),
            );
        }
        status = status.child(space().truncate().text_color(rgb(t.link)).child(
            if self.match_number(self.active).is_some() && self.data_mode()
                || !self.panes.is_empty() && matches!(self.message.as_str(), "Saved" | "Saving…")
            {
                String::new()
            } else {
                self.tr(&self.message).to_owned()
            },
        ));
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
                .child(lang)
                .when(d.rich(&p.path), |s| {
                    s.child(self.tr(match (p.mode, d.template()) {
                        (Mode::Live, Some(_)) if d.schema.is_some() => "Trajectory",
                        (Mode::Live, Some(t)) if t.is_table() => "Table",
                        (Mode::Live, Some(_)) => "Structure",
                        _ => p.mode.name(),
                    }))
                })
                .when(self.docks.frame.width >= 640., |s| {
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
                        .child(format!("{}:{}", d.first_line() + n + 1, col + 1))
                        .on_click(cx.listener(|v, _, w, cx| v.command("line", w, cx))),
                );
        }
        status
    }
}
impl Render for Violet {
    // hygiene: allow-long(reason="This is the root window composition in paint order. Panels are implemented in ui/ modules.")
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Demand is rebuilt from visible panes. Submitted jobs are tracked independently.
        self.cache.pending.clear();
        if let Some(view) = &self.enlarged {
            return div()
                .size_full()
                .relative()
                .track_focus(&self.focus)
                .font(self.fonts.sans.clone())
                .text_size(px(14.))
                .text_color(rgb(self.theme.text))
                .on_key_down(cx.listener(Self::key))
                .child(view.render(self, cx))
                .children(self.overlay(w, cx));
        }
        self.diagram_tiles.clear(w);
        if self.docs.is_empty() {
            self.release_closed(w, cx)
        }
        self.parse_visible();
        if self.chrome.is_none() && !self.panes.is_empty() {
            self.chrome = Some(Chrome::new(cx));
        }
        if let Some(cache) = &self.chrome {
            cache.track(cx);
        }
        self.follow_data_cursor();
        self.visible_logs(cx);
        self.check_pdf(w);
        let pdf = self
            .panes
            .get(self.active)
            .is_some_and(|p| self.showing_pdf(&p.path));
        let trace = self.first_render
            && tracing::enabled!(tracing::Level::INFO)
            && self
                .roots
                .first()
                .and_then(|p| self.dirs.get(p))
                .is_some_and(|dir| !dir.loading || !dir.children.is_empty());
        let start = self.start;
        if trace {
            self.first_render = false;
        }
        let t = self.theme;
        let sw = f32::from(w.viewport_size().width);
        let split = self.panes.len() > 1 || pdf && !tex::is_pdf(&self.pane().path);
        let frame = self.docks.layout(
            sw,
            f32::from(w.viewport_size().height),
            split,
            self.zen,
            self.review_mode(),
        );
        let center_width = frame.center;
        self.prepare_readers(center_width);
        let selected = self
            .panes
            .get(self.active)
            .and_then(|pane| self.tabs.iter().position(|p| *p == pane.path));
        self.navigation
            .strip
            .update(center_width, self.tabs.len(), selected);
        let mut main = row()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden();
        if frame.left_docked {
            main = main.child(self.panel(Slot::Side, cx)).child(
                div()
                    .h_full()
                    .w(px(3.))
                    .flex_shrink_0()
                    .border_l_1()
                    .border_color(rgb(t.line))
                    .cursor_col_resize()
                    .hover(move |s| s.bg(rgb(t.accent)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|v, _, _, _| v.drag = Some(Drag::Sidebar)),
                    ),
            );
        }
        let mut center = div()
            .flex()
            .flex_col()
            .h_full()
            .flex_1()
            .min_w_0()
            .bg(rgb(t.paper));
        if !self.zen {
            center = center.child(self.panel(Slot::Tabs, cx))
        }
        let mut content = row().flex_1().min_h_0().w_full();
        if self.panes.is_empty() && self.first_trace.is_some() {
            content = content.child(self.trace_preview())
        } else if self.panes.is_empty() {
            content = content.child(self.home(cx));
        } else {
            if pdf {
                let standalone = tex::is_pdf(&self.pane().path);
                if !standalone {
                    content = content.child(self.pane_ui(self.active, cx).flex_1())
                }
                content = content.child(self.pdf_pane(standalone, cx));
            } else {
                content = content.child(self.pane_ui(0, cx));
                if self.panes.len() == 2 {
                    content = content
                        .child(
                            div()
                                .w(px(3.))
                                .h_full()
                                .cursor_col_resize()
                                .bg(rgb(t.line))
                                .hover(move |d| d.bg(rgb(t.accent)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|v, _, _, _| v.drag = Some(Drag::Divider)),
                                ),
                        )
                        .child(self.pane_ui(1, cx));
                }
            }
        }
        main = main.child(center.child(content));
        if frame.right_docked {
            main = main.child(self.panel(Slot::Outline, cx))
        }
        if frame.left_floating || frame.right_floating {
            main = main.child(self.drawer(frame.left_floating, cx));
        }
        let main = row()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .when(!self.zen, |d| d.child(self.rail(cx)))
            .child(main);
        let overlay = self.overlay(w, cx);
        div()
            .relative()
            .track_focus(&self.focus)
            .drag_over::<gpui::ExternalPaths>(move |s, _, _, _| {
                s.border_1().border_color(rgb(t.accent))
            })
            .on_drag_move::<gpui::ExternalPaths>(|e, w, cx| {
                // GPUI 0.3 translates a native FileDrop to a mouse event
                // *after* choosing the input modality. An external drag
                // following a keystroke would otherwise fail its hover test.
                // Re-deliver that movement after dispatch, never the drop.
                if w.last_input_was_keyboard() {
                    let moved = e.event.clone();
                    w.defer(cx, move |w, cx| {
                        if cx.has_active_drag() && w.last_input_was_keyboard() {
                            w.dispatch_event(gpui::InputEvent::to_platform_input(moved), cx);
                        }
                    });
                }
            })
            .on_drop(cx.listener(Self::drop_paths))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(t.paper))
            .text_color(rgb(t.text))
            .font(self.fonts.sans.clone())
            .text_size(px(14.))
            .line_height(px(20.))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, cx| v.end_drag(cx)))
            .on_mouse_down(MouseButton::Left, |e, w, _| {
                use gpui::ResizeEdge::*;
                let s = w.viewport_size();
                let p = e.position;
                let edge = match (
                    p.x < px(4.),
                    p.y < px(4.),
                    p.x > s.width - px(4.),
                    p.y > s.height - px(4.),
                ) {
                    (true, true, _, _) => TopLeft,
                    (_, true, true, _) => TopRight,
                    (true, _, _, true) => BottomLeft,
                    (_, _, true, true) => BottomRight,
                    (true, _, _, _) => Left,
                    (_, true, _, _) => Top,
                    (_, _, true, _) => Right,
                    (_, _, _, true) => Bottom,
                    _ => return,
                };
                w.start_window_resize(edge);
            })
            .when(!self.zen, |d| d.child(self.panel(Slot::Title, cx)))
            .child(main)
            .when(!self.zen, |d| d.child(self.panel(Slot::Status, cx)))
            .children(overlay)
            .when(trace, |d| {
                d.child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, _, _| {
                            tracing::info!(
                                elapsed_ms = start.elapsed().as_millis(),
                                "root entries painted"
                            )
                        },
                    )
                    .absolute()
                    .size(px(1.)),
                )
            })
    }
}
