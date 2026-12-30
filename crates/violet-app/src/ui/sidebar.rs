//! Virtualized sidebar panels for files, outlines, and repositories.
use super::*;
impl Violet {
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
    // hygiene: allow-long(reason="Select exactly one panel while sharing the same sidebar header and layout.")
    pub(super) fn sidebar(&self, cx: &Context<Self>) -> Div {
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
                    .child(self.tool("search", Icon::Search, self.side == Side::Review, cx))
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
            Side::Modules => self.module_panel(cx).into_any_element(),
            Side::Memory => self.memory_panel(cx).into_any_element(),
            Side::Review => self.review_panel(cx).into_any_element(),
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
                                    .w(px((v.side_width - 12.).max(120.)))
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
                                    .child(space().truncate().child(text))
                                    .when_some(file, |d, file| {
                                        let diff = file.clone();
                                        let staged = file.clone();
                                        d.when(file.is_absolute(), |d| {
                                            d.child(
                                                action(
                                                    "changes",
                                                    Icon::FileDiff,
                                                    v.tr("Working changes"),
                                                    t,
                                                    false,
                                                )
                                                .on_click(cx.listener(move |v, _, _, cx| {
                                                    cx.stop_propagation();
                                                    v.inspection(diff.clone(), ws::GitView::Changes)
                                                })),
                                            )
                                            .child(
                                                action(
                                                    "staged",
                                                    Icon::Layers,
                                                    v.tr("Staged changes"),
                                                    t,
                                                    false,
                                                )
                                                .on_click(cx.listener(move |v, _, _, cx| {
                                                    cx.stop_propagation();
                                                    v.inspection(
                                                        staged.clone(),
                                                        ws::GitView::Staged,
                                                    )
                                                })),
                                            )
                                        })
                                        .cursor_pointer()
                                        .hover(move |d| d.bg(rgb(t.hover)))
                                        .on_click(
                                            cx.listener(move |v, _, _, cx| {
                                                v.open(file.clone(), None, false, false);
                                                cx.notify()
                                            }),
                                        )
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
}
