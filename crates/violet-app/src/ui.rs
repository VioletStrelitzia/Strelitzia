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
mod enlarged;
pub(super) use chrome::Chrome;
use chrome::Slot;
mod history;
mod pane;
mod preferences;
mod structured;
mod trace;
pub(super) use enlarged::Enlarged;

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
        let label = COMMANDS.iter().find(|c| c.0 == id).map_or(id, |c| c.1);
        action(id, i, self.tr(label), self.theme, on)
            .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx)))
    }
    fn titlebar(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let name = self
            .roots
            .first()
            .map_or_else(|| "Violet".into(), |p| filename(p));
        row()
            .h(px(38.))
            .px_2()
            .gap_1()
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(
                div()
                    .px_2()
                    .text_size(px(19.))
                    .font_family(self.fonts.serif.family.clone())
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(t.text))
                    .child("Violet"),
            )
            .child(self.tool("sidebar", Icon::PanelLeft, false, cx))
            .child(self.tool("back", Icon::ArrowLeft, false, cx))
            .child(self.tool("forward", Icon::ArrowRight, false, cx))
            .child(
                space()
                    .h_full()
                    .when(cfg!(windows), |d| {
                        d.window_control_area(gpui::WindowControlArea::Drag)
                    })
                    .on_mouse_down(MouseButton::Left, |e, w, _| {
                        if e.click_count == 2 {
                            w.zoom_window()
                        } else {
                            w.start_window_move()
                        }
                    }),
            )
            .child(
                row()
                    .id("open-quick")
                    .rounded(px(6.))
                    .h(px(26.))
                    .w(relative(0.33))
                    .min_w_0()
                    .bg(rgb(t.raised))
                    .text_color(rgb(t.muted))
                    .text_size(px(13.))
                    .gap_2()
                    .justify_center()
                    .px_2()
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .on_click(cx.listener(|v, _, w, cx| v.command("quick", w, cx)))
                    .child(icon(Icon::Search, 13.))
                    .child(div().truncate().child(name)),
            )
            .child(
                space()
                    .h_full()
                    .when(cfg!(windows), |d| {
                        d.window_control_area(gpui::WindowControlArea::Drag)
                    })
                    .on_mouse_down(MouseButton::Left, |e, w, _| {
                        if e.click_count == 2 {
                            w.zoom_window()
                        } else {
                            w.start_window_move()
                        }
                    }),
            )
            .child(self.tool(
                "theme",
                if t.dark { Icon::Sun } else { Icon::Moon },
                false,
                cx,
            ))
            .child(self.tool("commands", Icon::Command, false, cx))
            .child(self.settings_button(cx))
            .child(div().w(px(1.)).h(px(15.)).mx_1().bg(rgb(t.line)))
            .child(
                action("min", Icon::Minus, self.tr("Minimize"), t, false)
                    .on_click(|_, w, _| w.minimize_window()),
            )
            .child(
                action("zoom", Icon::Square, self.tr("Maximize"), t, false)
                    .on_click(|_, w, _| w.zoom_window()),
            )
            .child(self.tool("quit", Icon::X, false, cx))
    }
    fn files(&self, cx: &Context<Self>) -> AnyElement {
        uniform_list(
            "folders",
            self.tree.len,
            cx.processor(|v, r: Range<usize>, _, cx| {
                let t = v.theme;
                r.map(|ix| {
                    let (path, dir, depth) = v.tree.row(ix, &v.dirs);
                    let root = depth == 0;
                    let active = v.panes.get(v.active).is_some_and(|p| p.path == path);
                    let focused = v.tree_focus.as_ref() == Some(&path);
                    let expanded = v.dirs.contains_key(&path);
                    let git = v
                        .repo(&path)
                        .and_then(|repo| repo.status(&path))
                        .map(str::to_owned);
                    let sym = if dir {
                        if expanded {
                            Icon::FolderOpen
                        } else {
                            Icon::Folder
                        }
                    } else {
                        file_icon(&path)
                    };
                    let color = if dir {
                        t.muted
                    } else if active || markdown(&path) {
                        t.link
                    } else if image(&path) {
                        t.type_name
                    } else {
                        t.faint
                    };
                    let title = if root && let Some(host) = ws::host(&path) {
                        format!("{host}  /  {}", filename(&path))
                    } else {
                        filename(&path)
                    };
                    let target = path.clone();
                    row()
                        .id(("entry", ix))
                        .w_full()
                        .h(px(29.))
                        .rounded(px(5.))
                        .pr_2()
                        .pl(px(
                            (depth as f32 * 14.).min((v.side_width - 90.).max(20.)) + 4.
                        ))
                        .gap(px(6.))
                        .cursor_pointer()
                        .text_color(rgb(if active || root { t.text } else { t.muted }))
                        .when(root, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .when(active, |d| d.bg(rgb(t.active)))
                        .when(focused && !active, |d| d.bg(rgb(t.hover)))
                        .when(!active, |d| d.hover(move |d| d.bg(rgb(t.hover))))
                        .child(
                            div()
                                .w(px(10.))
                                .flex_shrink_0()
                                .text_color(rgb(t.faint))
                                .when(dir, |d| {
                                    d.child(icon(
                                        if expanded {
                                            Icon::ChevronDown
                                        } else {
                                            Icon::ChevronRight
                                        },
                                        11.,
                                    ))
                                }),
                        )
                        .child(icon(sym, 14.).text_color(rgb(color)))
                        .child(space().truncate().child(title))
                        .when_some(git, |d, state| {
                            d.child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(rgb(if state == "?" {
                                        t.literal
                                    } else {
                                        t.number
                                    }))
                                    .child(state),
                            )
                        })
                        .when(v.dirs.get(&path).is_some_and(|d| d.loading), |d| {
                            d.child("…")
                        })
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                v.dismiss();
                                v.tree_focus = Some(if dir {
                                    target.clone()
                                } else {
                                    target.parent().unwrap_or(&target).to_owned()
                                });
                                v.tree_menu = Some(Menu {
                                    path: target.clone(),
                                    dir,
                                    position: e.position,
                                    selected: None,
                                });
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                            v.tree_focus = Some(if dir {
                                path.clone()
                            } else {
                                path.parent()
                                    .or_else(|| v.roots.first().map(PathBuf::as_path))
                                    .unwrap_or(&path)
                                    .to_owned()
                            });
                            if dir {
                                v.toggle_dir(path.clone())
                            } else {
                                v.open(path.clone(), None, false, e.click_count() < 2)
                            }
                            cx.notify();
                        }))
                })
                .collect()
            }),
        )
        .flex_1()
        .w_full()
        .into_any_element()
    }
    fn sidebar(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut col = div()
            .flex()
            .flex_col()
            .w(px(self.side_width))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .overflow_hidden()
            .child(
                row()
                    // Repeated command IDs must not share GPUI's pending click state.
                    .id("sidebar-actions")
                    .h(px(40.))
                    .flex_shrink_0()
                    .gap_1()
                    .px_2()
                    .child(self.tool("files", Icon::Files, self.side == Side::Files, cx))
                    .child(self.tool("search", Icon::Search, false, cx))
                    .child(self.tool(
                        "git",
                        Icon::GitBranch,
                        matches!(self.side, Side::Git | Side::History),
                        cx,
                    ))
                    .child(self.tool("outline", Icon::ListTree, self.side == Side::Outline, cx))
                    .child(space())
                    .child(self.tool("new-folder", Icon::FolderPlus, false, cx))
                    .child(self.tool("new", Icon::FilePlus, false, cx)),
            );
        let section = match self.side {
            Side::Files => self.files(cx),
            Side::Outline => {
                let count = self
                    .panes
                    .get(self.active)
                    .map_or(0, |_| self.current().doc.outline.len());
                uniform_list(
                    "outline-list",
                    count,
                    cx.processor(move |v, range: Range<usize>, _, cx| {
                        let Some(pane) = v.panes.get(v.active) else {
                            return vec![];
                        };
                        let file=&v.docs[&pane.path];
                        let doc = &file.doc;
                        let text=file.buffer.text();
                        let code=matches!(&file.analysis,Analysis::Code(ext) if !matches!(ext.as_str(),"tex"|"latex"));
                        let cursor=text.byte_to_line(pane.cursor());
                        let current=doc.outline.partition_point(|(n,_)| *n<=cursor).checked_sub(1);
                        range
                            .map(|index| {
                                let (n, title) = &doc.outline[index];
                                let n = *n;
                                let left=if code {
                                    let line=text.line(n.min(text.len_lines()-1));
                                    let spaces=line.chars().take(16).take_while(|c|matches!(c,' '|'\t'))
                                        .map(|c|if c=='\t'{4}else{1}).sum::<usize>();
                                    12.+spaces.min(16) as f32*3.
                                }else {4. + doc.rows.heading(n) as f32 * 10.};
                                row()
                                    .id(("heading", index))
                                    .pl(px(left))
                                    .pr_2()
                                    .gap_2()
                                    .h(px(30.))
                                    .truncate()
                                    .when(code && current==Some(index),|d|d.bg(rgb(t.active)).text_color(rgb(t.link)))
                                    .hover(move |d| d.bg(rgb(t.hover)))
                                    .cursor_pointer()
                                    .child(space().truncate().child(title.clone()))
                                    .when(code,|d|d.child(div().text_color(rgb(t.faint)).text_size(px(11.)).child((n+1).to_string())))
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        let p = v.pane().path.clone();
                                        v.switch(p, Some(n + 1), false, true);
                                        cx.notify()
                                    }))
                            })
                            .collect()
                    }),
                )
                .flex_1()
                .into_any_element()
            }
            Side::History => self.commit_history(cx).into_any_element(),
            Side::Git => {
                let count: usize = self.repos.values().map(|repo| 1 + repo.files().len()).sum();
                uniform_list(
                    "repo-list",
                    count.max(1),
                    cx.processor(move |v, range: Range<usize>, _, cx| {
                        let mut repos = v.repos.values().peekable();
                        let mut first = 0;
                        range
                            .map(|i| {
                                while let Some(repo) = repos.peek()
                                    && i > first + repo.files().len()
                                {
                                    first += 1 + repo.files().len();
                                    repos.next();
                                }
                                let (file, text) = match repos.peek() {
                                    None => (None, v.tr("No repositories").into()),
                                    Some(repo) if first == i => (
                                        None,
                                        match repo.divergence {
                                            Some((ahead, behind)) if ahead != 0 || behind != 0 => {
                                                format!(
                                                    "↑{ahead} ↓{behind}  {}  /  {}",
                                                    filename(&repo.root),
                                                    repo.branch
                                                )
                                            }
                                            _ => format!(
                                                "{}  /  {}",
                                                filename(&repo.root),
                                                repo.branch
                                            ),
                                        },
                                    ),
                                    Some(repo) => {
                                        let (path, status) = &repo.files()[i - first - 1];
                                        let name = path.strip_prefix(&repo.root).unwrap_or(path);
                                        (
                                            Some(path.clone()),
                                            format!("{status}   {}", name.display()),
                                        )
                                    }
                                };
                                let root =
                                    repos.peek().filter(|_| first == i).map(|r| r.root.clone());
                                row()
                                    .id(("git-item", i))
                                    .h(px(29.))
                                    .px_2()
                                    .truncate()
                                    .text_color(rgb(if file.is_some() { t.muted } else { t.link }))
                                    .when_some(root, |d, root| {
                                        d.gap_2()
                                            .cursor_pointer()
                                            .child(icon(Icon::GitGraph, 15.))
                                            .hover(move |d| d.bg(rgb(t.hover)))
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                v.show_history(root.clone(), 0);
                                                cx.notify()
                                            }))
                                    })
                                    .child(text)
                                    .when_some(file, |d, file| {
                                        d.cursor_pointer()
                                            .hover(move |d| d.bg(rgb(t.hover)))
                                            .on_click(cx.listener(move |v, _, _, cx| {
                                                v.open(file.clone(), None, false, false);
                                                cx.notify()
                                            }))
                                    })
                            })
                            .collect()
                    }),
                )
                .flex_1()
                .into_any_element()
            }
        };
        col = col.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .px(px(6.))
                .child(section),
        );
        col
    }
    fn tabs(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut tabs = row()
            .id("tab-strip")
            .flex_1()
            .h_full()
            .overflow_x_scroll()
            .gap(px(2.))
            .px_1();
        for (ix, path) in self.tabs.iter().enumerate() {
            let active = !self.panes.is_empty() && self.pane().path == *path;
            let preview = self.preview.as_ref() == Some(path);
            let dirty = self.docs.get(path).is_some_and(FileDoc::unsaved);
            let p = path.clone();
            let close = p.clone();
            tabs = tabs.child(
                row()
                    .id(("tab", ix))
                    .rounded(px(5.))
                    .h(px(30.))
                    .min_w(px(95.))
                    .max_w(px(215.))
                    .flex_shrink_0()
                    .px_2()
                    .gap_2()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(rgb(t.paper)).border_1().border_color(rgb(t.line))
                    })
                    .when(!active, |d| d.hover(move |d| d.bg(rgb(t.hover))))
                    .child(icon(file_icon(path), 14.).text_color(rgb(if active {
                        t.link
                    } else {
                        t.faint
                    })))
                    .child(
                        div()
                            .truncate()
                            .when(preview, |d| d.italic())
                            .text_size(px(13.))
                            .text_color(rgb(if active { t.text } else { t.muted }))
                            .child(self.tab_title(path)),
                    )
                    .child(
                        row()
                            .id(("close-tab", ix))
                            .size(px(17.))
                            .justify_center()
                            .rounded(px(4.))
                            .hover(move |d| d.bg(rgb(t.hover)))
                            .text_color(rgb(if dirty { t.link } else { t.faint }))
                            .child(icon(if dirty { Icon::Circle } else { Icon::X }, 11.))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.close(&close, false);
                                cx.notify()
                            })),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, _| v.drag = Some(Drag::Tab(ix))),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |v, _, _, cx| {
                            if let Some(Drag::Tab(from)) = v.drag
                                && from != ix
                                && from < v.tabs.len()
                            {
                                let p = v.tabs.remove(from);
                                v.tabs.insert(ix, p);
                                cx.notify();
                            }
                        }),
                    )
                    .on_click(cx.listener(move |v, e: &gpui::ClickEvent, _, cx| {
                        if !v.tabs.contains(&p) {
                            return;
                        }
                        if e.click_count() > 1 && v.preview.as_ref() == Some(&p) {
                            v.preview = None;
                        }
                        v.switch(p.clone(), None, false, true);
                        cx.notify()
                    })),
            );
        }
        row()
            .h(px(36.))
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .border_b_1()
            .border_color(rgb(t.line))
            .child(tabs)
            .child(self.tool("new", Icon::Plus, false, cx))
            .child(self.tool(
                if self.panes.len() > 1 {
                    "unsplit"
                } else {
                    "split"
                },
                Icon::Columns2,
                self.panes.len() > 1,
                cx,
            ))
            .pr_1()
    }
    fn status(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut status = row()
            .h(px(24.))
            .border_t_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.panel))
            .px_3()
            .gap_3()
            .text_color(rgb(t.faint))
            .text_size(px(12.))
            .font(self.fonts.mono.clone())
            .flex_shrink_0()
            .overflow_hidden();
        let path = self
            .panes
            .get(self.active)
            .map(|p| &p.path)
            .or(self.roots.first());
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
        status = status.child(
            space()
                .truncate()
                .text_color(rgb(t.link))
                .child(self.tr(&self.message).to_owned()),
        );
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
                .when(d.readonly, |s| s.child(self.tr("Read only")))
                .child(lang)
                .when(d.rich(&p.path), |s| {
                    s.child(self.tr(match (p.mode, d.template()) {
                        (Mode::Live, Some(_)) if d.schema.is_some() => "Trajectory",
                        (Mode::Live, Some(t)) if t.is_table() => "Table",
                        (Mode::Live, Some(_)) => "Structure",
                        _ => p.mode.name(),
                    }))
                })
                .child(if d.buffer.crlf { "CRLF" } else { "LF" })
                .child(if d.readonly && !image(&p.path) {
                    self.tr("Preview")
                } else {
                    "UTF-8"
                })
                .child(format!("{}:{}", d.first_line() + n + 1, col + 1));
        }
        status
    }
    fn file_menu(&self, menu: &Menu, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let items = self.menu_items(menu);
        let size = w.viewport_size();
        let x = menu.position.x.min(size.width - px(206.)).max(px(4.));
        let y = menu
            .position
            .y
            .min(size.height - px(16. + 30. * items.len() as f32))
            .max(px(4.));
        let panel = div()
            .absolute()
            .left(x)
            .top(y)
            .w(px(200.))
            .p_1()
            .rounded(px(7.))
            .shadow_lg()
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.raised))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(items.iter().copied().enumerate().map(|(i, item)| {
                let (label, symbol) = match item {
                    Item::Open => ("Open", Icon::File),
                    Item::Split => ("Open to the side", Icon::Columns2),
                    Item::NewFile => ("New file…", Icon::FilePlus),
                    Item::NewFolder => ("New folder…", Icon::FolderPlus),
                    Item::Search => ("Find in folder…", Icon::Search),
                    Item::Rename => ("Rename…", Icon::PencilLine),
                    Item::Duplicate => ("Duplicate…", Icon::CopyPlus),
                    Item::Copy => ("Copy path", Icon::Copy),
                    Item::Refresh => ("Refresh", Icon::RefreshCw),
                    Item::Remove => ("Remove from workspace", Icon::FolderMinus),
                    Item::Delete => ("Delete…", Icon::Trash2),
                };
                row()
                    .id(("file-action", i))
                    .h(px(30.))
                    .px_2()
                    .gap_2()
                    .text_size(px(13.))
                    .rounded(px(4.))
                    .text_color(rgb(if item == Item::Delete {
                        t.accent
                    } else {
                        t.text
                    }))
                    .cursor_pointer()
                    .when(menu.selected == Some(i), |d| d.bg(rgb(t.active)))
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .child(icon(symbol, 14.))
                    .child(self.tr(label))
                    .on_click(cx.listener(move |v, _, _, cx| v.choose_tree_item(item, cx)))
            }));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.tree_menu = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, _, cx| {
                    v.tree_menu = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(panel)
    }
    fn overlay(&self, w: &Window, cx: &Context<Self>) -> Option<Div> {
        let t = self.theme;
        let width = f32::from(w.viewport_size().width);
        let height = f32::from(w.viewport_size().height);
        let wrap = div()
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_start()
            .pt(px((height * 0.1).min(76.)))
            .bg(rgba(0x00000033))
            .occlude();
        let panel = div()
            .flex()
            .flex_col()
            .w(px((width - 50.).clamp(280., 640.)))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(t.line))
            .bg(rgb(t.paper))
            .shadow_lg()
            .overflow_hidden();
        if let Some(dialog) = &self.dialog {
            let (title, options) = match dialog {
                Dialog::Delete(path, dir) => (
                    if self.chinese() {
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
                    },
                    vec!["Cancel", "Delete"],
                ),
                Dialog::Close(p) => (
                    if self.chinese() {
                        format!("保存对“{}”的修改？", self.tab_title(p))
                    } else {
                        format!("Save changes to {}?", filename(p))
                    },
                    vec!["Cancel", "Discard", "Save"],
                ),
                Dialog::Quit => (
                    self.tr("Unsaved changes in open files").into(),
                    vec!["Cancel", "Discard all"],
                ),
                Dialog::Conflict(p, hash) => (
                    if let Some(host) = ws::host(p) {
                        if self.chinese() {
                            format!("“{}”已在 {host} 上更改", filename(p))
                        } else {
                            format!("{} changed on {host}", filename(p))
                        }
                    } else if self.chinese() {
                        format!("“{}”已在磁盘上更改", filename(p))
                    } else {
                        format!("{} has changed on disk", filename(p))
                    },
                    if hash.is_some() {
                        vec!["Cancel", "Reload", "Save as…", "Overwrite"]
                    } else {
                        vec!["Cancel", "Save as…"]
                    },
                ),
            };
            let buttons = options.into_iter().map(|name| {
                row()
                    .id(name)
                    .px_3()
                    .h(px(30.))
                    .rounded(px(5.))
                    .bg(rgb(t.raised))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.active)))
                    .child(self.tr(name))
                    .on_click(cx.listener(move |v, _, w, cx| v.answer(name, w, cx)))
            });
            return Some(
                wrap.child(
                    panel
                        .gap_4()
                        .p_4()
                        .child(div().truncate().child(title))
                        .child(row().flex_wrap().gap_2().justify_end().children(buttons)),
                ),
            );
        }
        if let Some(menu) = &self.tree_menu {
            return Some(self.file_menu(menu, w, cx));
        }
        if let Some(selected) = self.settings.row {
            return Some(self.preferences(selected, height, cx));
        }
        let p = self.palette.as_ref()?;
        if p.message.is_some() {
            return Some(wrap.child(self.message_input(width, height, cx)));
        }
        let mut body = panel.p_1();
        for ix in 0..if p.kind == Kind::Replace { 2 } else { 1 } {
            let active = ix == p.field;
            let field = p.fields[ix].text();
            let (s, sel) = if active && let Some(m) = &self.ime {
                (m.rope.to_string(), m.selection)
            } else {
                (field.to_string(), p.sel[ix])
            };
            let focus = self.focus.clone();
            let entity = cx.entity();
            let fonts = self.fonts.clone();
            let input = canvas(
                |_, _, _| (),
                move |bounds, _, w, cx| {
                    let mut run = fonts.run(s.len(), Ink::Normal, true, false, t);
                    run.font = fonts.mono.clone();
                    let layout =
                        w.text_system()
                            .shape_line(SharedString::from(s), px(15.), &[run], None);
                    let x = layout.x_for_index(sel.head);
                    let origin =
                        bounds.origin - point((x - bounds.size.width + px(8.)).max(px(0.)), px(0.));
                    if active {
                        let caret = Bounds::new(origin + point(x, px(4.)), size(px(1.5), px(22.)));
                        w.handle_input(&focus, ElementInputHandler::new(caret, entity), cx);
                    }
                    w.with_content_mask(Some(ContentMask { bounds }), |w| {
                        if active {
                            let r = sel.range();
                            let a = layout.x_for_index(r.start);
                            let b = layout.x_for_index(r.end);
                            let rect = Bounds::new(
                                origin + point(a, px(4.)),
                                size((b - a).max(px(1.5)), px(22.)),
                            );
                            if r.is_empty() {
                                w.paint_quad(fill(rect, rgb(t.accent)))
                            } else {
                                w.paint_quad(fill(rect, rgba(0x8ea4ff66)))
                            }
                        }
                        let _ = layout.paint(origin, px(30.), TextAlign::Left, None, w, cx);
                    });
                },
            )
            .size_full();
            let mut field = row()
                .id(("input", ix))
                .h(px(40.))
                .px_2()
                .gap_2()
                .border_b_1()
                .border_color(rgb(t.line))
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.ime = None;
                    if let Some(p) = &mut v.palette {
                        p.field = ix;
                    }
                    cx.notify()
                }))
                .child(
                    icon(
                        if p.kind == Kind::Connect {
                            Icon::Server
                        } else if matches!(p.kind, Kind::Entry(_) | Kind::Value(_)) {
                            Icon::PencilLine
                        } else if ix == 0 {
                            Icon::Search
                        } else {
                            Icon::ReplaceAll
                        },
                        16.,
                    )
                    .text_color(rgb(t.link)),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(rgb(t.faint))
                        .child(self.tr(if ix == 1 { "With" } else { p.kind.title() })),
                )
                .child(space().h(px(30.)).child(input));
            if ix == 0 {
                if matches!(p.kind, Kind::Search | Kind::SearchOpen | Kind::SearchFolder) {
                    if let Some(dir) = &p.target {
                        field = field.child(
                            div()
                                .max_w(px(112.))
                                .truncate()
                                .text_size(px(12.))
                                .text_color(rgb(t.muted))
                                .child(filename(dir)),
                        );
                    }
                    for (id, symbol, label, kind) in [
                        (
                            "workspace-search",
                            Icon::Folder,
                            "Search workspace",
                            Kind::Search,
                        ),
                        (
                            "open-search",
                            Icon::Files,
                            "Search open files",
                            Kind::SearchOpen,
                        ),
                    ] {
                        field = field.child(
                            action(id, symbol, self.tr(label), t, p.kind == kind).on_click(
                                cx.listener(move |v, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(p) = &mut v.palette
                                        && p.kind != kind
                                    {
                                        p.kind = kind;
                                        p.target = None;
                                        v.ime = None;
                                        v.update_query(cx);
                                    }
                                }),
                            ),
                        );
                    }
                }
                if p.kind.is_find() {
                    for (id, icon, label, enabled) in [
                        (
                            "case",
                            Icon::CaseSensitive,
                            "Match case",
                            !self.find.options.ignore_case,
                        ),
                        (
                            "word",
                            Icon::WholeWord,
                            "Whole word",
                            self.find.options.whole_word,
                        ),
                    ] {
                        field = field.child(action(id, icon, self.tr(label), t, enabled).on_click(
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.toggle_find_option(id, cx);
                            }),
                        ));
                    }
                }
                field = field
                    .child(
                        div()
                            .text_color(rgb(t.faint))
                            .text_size(px(12.))
                            .child(if p.busy {
                                "…".into()
                            } else if p.kind.is_find() && self.search_is_stale() {
                                self.tr("Document changed · search again").into()
                            } else if !p.note.is_empty() {
                                self.tr(&p.note).to_owned()
                            } else if matches!(
                                p.kind,
                                Kind::Entry(_) | Kind::Connect | Kind::Value(_)
                            ) {
                                String::new()
                            } else {
                                let count = self.result_count();
                                if p.kind.is_find() && count > 0 {
                                    format!("{} / {count}", p.index + 1)
                                } else {
                                    count.to_string()
                                }
                            }),
                    )
                    .child(
                        action("dismiss", Icon::X, self.tr("Close"), t, false).on_click(
                            cx.listener(|v, _, _, cx| {
                                v.dismiss();
                                cx.notify();
                            }),
                        ),
                    );
            } else {
                for (name, all) in [("Replace", false), ("Replace all", true)] {
                    field = field.child(
                        row()
                            .id(name)
                            .h(px(26.))
                            .px_2()
                            .rounded(px(4.))
                            .bg(rgb(t.raised))
                            .text_size(px(12.))
                            .cursor_pointer()
                            .child(self.tr(name))
                            .on_click(cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.replace_matches(all, cx)
                            })),
                    );
                }
            }
            body = body.child(field);
        }
        if matches!(p.kind, Kind::Value(_)) {
            body = body.child(self.value_footer(cx));
        }
        let count = self.result_count();
        if count > 0 {
            let list = uniform_list(
                "query-results",
                count,
                cx.processor(move |v, range: Range<usize>, _, cx| {
                    let Some(p) = v.palette.as_ref() else {
                        return vec![];
                    };
                    range
                        .filter_map(|ix| {
                            let (sym, left, right) = if p.kind.is_find() {
                                let (snippet, line, column) = v.match_preview(ix)?;
                                (Icon::CornerDownLeft, snippet, format!("{line}:{column}"))
                            } else {
                                match p.items.get(ix)? {
                                    Choice::Schema(id, label) => {
                                        (Icon::Route, label.clone(), id.clone())
                                    }
                                    Choice::Command(id, label) => {
                                        (Icon::ChevronRight, v.tr(label).to_owned(), v.shortcut(id))
                                    }
                                    Choice::Open(hit) if matches!(p.kind, Kind::Events(..)) => (
                                        Icon::MessagesSquare,
                                        hit.label.clone(),
                                        format!("#{}", hit.line),
                                    ),
                                    Choice::Open(hit) => (
                                        file_icon(&hit.path),
                                        hit.label.clone(),
                                        if matches!(p.kind, Kind::Complete(_)) {
                                            v.tr("Current file").to_owned()
                                        } else if p.kind != Kind::Quick {
                                            format!("{}:{}", filename(&hit.path), hit.line)
                                        } else {
                                            filename(hit.path.parent().unwrap_or(&hit.path))
                                        },
                                    ),
                                }
                            };
                            Some(
                                row()
                                    .id(("match", ix))
                                    .h(px(34.))
                                    .w_full()
                                    .px_2()
                                    .gap_2()
                                    .rounded(px(5.))
                                    .cursor_pointer()
                                    .when(ix == p.index, |d| d.bg(rgb(t.active)))
                                    .when(ix != p.index, |d| d.hover(move |d| d.bg(rgb(t.hover))))
                                    .child(icon(sym, 14.).text_color(rgb(t.faint)))
                                    .child(space().truncate().child(left))
                                    .child(
                                        div()
                                            .max_w(px(190.))
                                            .truncate()
                                            .text_size(px(12.))
                                            .text_color(rgb(t.faint))
                                            .child(right),
                                    )
                                    .on_click(cx.listener(move |v, _, w, cx| {
                                        if let Some(p) = &mut v.palette {
                                            p.index = ix;
                                            v.choose(false, w, cx)
                                        }
                                    })),
                            )
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.query_scroll)
            .h(px((count as f32 * 34.).min(height * 0.55).min(400.)))
            .w_full();
            body = body.child(list);
        }
        Some(
            wrap.child(body.on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.dismiss();
                cx.notify()
            }))),
        )
    }
}
impl Render for Violet {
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
        self.side_width = self.side_width.min((sw * 0.46).max(160.));
        let narrow = (self.panes.len() > 1 || pdf) && sw < 840.;
        self.prepare_readers(
            sw - if self.sidebar && !self.zen && !narrow {
                self.side_width + 3.
            } else {
                0.
            },
        );
        let mut main = row().flex_1().min_h_0().w_full().overflow_hidden();
        if self.sidebar && !self.zen && !narrow {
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
        if self.panes.is_empty() {
            let mut empty = div()
                .id("empty-actions")
                .flex()
                .flex_col()
                .gap_3()
                .mx_auto()
                .w(px(248.))
                .text_color(rgb(t.muted))
                .child(
                    div()
                        .font_family(self.fonts.serif.family.clone())
                        .text_size(px(30.))
                        .mb_2()
                        .child("Violet"),
                );
            for (id, sym, label) in [
                ("open", Icon::FolderOpen, "Open file"),
                ("new", Icon::SquarePen, "New document"),
                ("folder", Icon::FolderPlus, "Add folder"),
            ] {
                empty = empty.child(
                    row()
                        .id(id)
                        .h(px(34.))
                        .gap_3()
                        .cursor_pointer()
                        .hover(move |d| d.text_color(rgb(t.link)))
                        .child(icon(sym, 17.))
                        .child(self.tr(label))
                        .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx))),
                )
            }
            content = content.child(empty);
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
