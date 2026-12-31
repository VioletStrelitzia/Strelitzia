//! Virtualized sidebar panels for files, outlines, and repositories.
use super::*;
impl Violet {
    fn empty_files(&self, cx: &Context<Self>) -> AnyElement {
        let t = self.theme;
        div()
            .flex()
            .flex_col()
            .p_2()
            .gap_1()
            .child(
                div()
                    .py_2()
                    .text_size(px(13.))
                    .text_color(rgb(t.faint))
                    .child(self.tr("No folder open")),
            )
            .children(
                [
                    ("folder", Icon::FolderOpen, "Open folder"),
                    ("ssh", Icon::Server, "Connect via SSH"),
                ]
                .map(|(id, sym, label)| {
                    let title = self.hint(id, label);
                    row()
                        .id(id)
                        .h(px(32.))
                        .px_2()
                        .gap_2()
                        .rounded(px(5.))
                        .text_size(px(13.))
                        .text_color(rgb(t.link))
                        .cursor_pointer()
                        .hover(move |d| d.bg(rgb(t.hover)))
                        .child(icon(sym, 15.))
                        .child(self.tr(label))
                        .tooltip(move |_, cx| cx.new(|_| Tip(title.clone(), t)).into())
                        .on_click(cx.listener(move |v, _, w, cx| v.command(id, w, cx)))
                }),
            )
            .into_any_element()
    }
    // hygiene: allow-long(reason="Virtual rows keep folder actions, focus and pause interactions bound to the same file identity.")
    fn files(&self, cx: &Context<Self>) -> AnyElement {
        if self.roots.is_empty() {
            return self.empty_files(cx);
        }
        uniform_list(
            "folders",
            self.tree.len,
            cx.processor(|v, r: Range<usize>, _, cx| {
                let t = v.theme;
                r.map(|ix| {
                    let (path, dir, depth) = v.tree.row(ix, &v.dirs);
                    let root = depth == 0;
                    let local_root = root && path.is_absolute() && !ws::remote(&path);
                    let paused = dir && v.navigation.paused.blocks(&path);
                    let pausing_path = path.clone();
                    let active = v.panes.get(v.active).is_some_and(|p| p.path == path);
                    let focused = v.docks.reveal.as_ref() == Some(&path)
                        || v.tree_focus.as_ref() == Some(&path) && !root;
                    let expanded = v.dirs.contains_key(&path);
                    let git = v
                        .repo(&path)
                        .and_then(|repo| repo.status(&path))
                        .map(str::to_owned);
                    let sym = if paused {
                        Icon::Lock
                    } else if root && ws::remote(&path) {
                        Icon::Server
                    } else if dir {
                        if expanded {
                            Icon::FolderOpen
                        } else {
                            Icon::Folder
                        }
                    } else {
                        file_icon(&path)
                    };
                    let color = if paused {
                        t.faint
                    } else if dir {
                        t.muted
                    } else if active || markdown(&path) {
                        t.link
                    } else if image(&path) {
                        t.type_name
                    } else {
                        t.faint
                    };
                    let title = if root {
                        v.root_label(&path)
                    } else {
                        filename(&path)
                    };
                    let tip = if dir || active {
                        ws::display_path(&path)
                    } else {
                        format!(
                            "{}\n{}",
                            ws::display_path(&path),
                            v.tr("Click to preview · double-click to keep open")
                        )
                    };
                    let target = path.clone();
                    row()
                        .id(("entry", ix))
                        .w_full()
                        .h(px(28.))
                        .text_size(px(13.))
                        .rounded(px(5.))
                        .pr_2()
                        .pl(px((depth as f32 * 14.)
                            .min((v.docks.frame.left - 90.).max(20.))
                            + 4.))
                        .gap(px(6.))
                        .cursor_pointer()
                        .text_color(rgb(if paused {
                            t.faint
                        } else if active || root {
                            t.text
                        } else {
                            t.muted
                        }))
                        .when(root, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .when(active, |d| d.bg(rgb(t.active)))
                        .when(focused && !active, |d| d.bg(rgb(t.selected)))
                        .when(!active, |d| d.hover(move |d| d.bg(rgb(t.hover))))
                        .child(
                            div()
                                .w(px(10.))
                                .flex_shrink_0()
                                .text_color(rgb(t.faint))
                                .when(dir && !paused, |d| {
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
                        .when(local_root, |d| {
                            let pending = v.navigation.resuming.contains(&path);
                            let tip = v.tr(if paused {
                                "Resume folder"
                            } else {
                                "Pause scanning, search and Git · keep open tabs"
                            });
                            d.child(
                                row()
                                    .id(("folder-activity", ix))
                                    .h(px(23.))
                                    .px_1()
                                    .gap_1()
                                    .rounded(px(4.))
                                    .flex_shrink_0()
                                    .text_size(px(12.))
                                    .text_color(rgb(if paused { t.accent } else { t.faint }))
                                    .hover(move |d| d.bg(rgb(t.raised)).text_color(rgb(t.text)))
                                    .child(icon(if paused { Icon::Play } else { Icon::Pause }, 13.))
                                    .when(paused, |d| {
                                        d.child(if pending { "…" } else { v.tr("Resume") })
                                    })
                                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.into(), t)).into())
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        cx.stop_propagation();
                                        if paused {
                                            v.resume_folder(pausing_path.clone(), cx)
                                        } else {
                                            v.pause_folder(pausing_path.clone())
                                        }
                                        cx.notify()
                                    })),
                            )
                        })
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
                        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |v, e: &gpui::MouseDownEvent, _, cx| {
                                v.dismiss();
                                v.docks.reveal = None;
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
                            v.docks.reveal = None;
                            v.tree_focus = Some(if dir {
                                path.clone()
                            } else {
                                path.parent()
                                    .or_else(|| v.roots.first().map(PathBuf::as_path))
                                    .unwrap_or(&path)
                                    .to_owned()
                            });
                            if paused {
                                v.prompt_resume(&path);
                            } else if dir {
                                v.toggle_dir(path.clone())
                            } else {
                                v.docks.close_drawers();
                                v.open(path.clone(), None, false, e.click_count() < 2)
                            }
                            cx.notify();
                        }))
                })
                .collect()
            }),
        )
        .track_scroll(&self.docks.tree_scroll)
        .flex_1()
        .w_full()
        .into_any_element()
    }
    pub(super) fn sidebar(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut col = div()
            .flex()
            .flex_col()
            .w(px(self.docks.frame.left))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(t.panel))
            .overflow_hidden()
            .when(!self.compact_search(), |s| {
                s.child(
                    row()
                        .id("sidebar-actions")
                        .h(px(36.))
                        .flex_shrink_0()
                        .gap_1()
                        .pl_3()
                        .pr_1()
                        .border_b_1()
                        .border_color(rgb(t.line))
                        .child(
                            space()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .truncate()
                                .child(self.tr(match self.docks.side {
                                    Side::Files => "Files",
                                    Side::Review => "Search",
                                    Side::Remote => "Remote workspaces",
                                    Side::Git | Side::History => "Git status",
                                    Side::Memory => "Document memory",
                                    Side::Modules => "Offline modules",
                                })),
                        )
                        .when(self.docks.side == Side::Files, |s| {
                            s.child(
                                action(
                                    "folder",
                                    Icon::FolderOpen,
                                    &self.hint(
                                        "folder",
                                        if self.roots.is_empty() {
                                            "Open folder"
                                        } else {
                                            "Add folder"
                                        },
                                    ),
                                    t,
                                    false,
                                )
                                .on_click(cx.listener(|v, _, w, cx| v.command("folder", w, cx))),
                            )
                            .when(!self.roots.is_empty(), |d| {
                                d.child(self.tool("new-folder", Icon::FolderPlus, false, cx))
                            })
                            .child(self.tool(
                                if self.roots.is_empty() {
                                    "scratch"
                                } else {
                                    "new"
                                },
                                Icon::FilePlus,
                                false,
                                cx,
                            ))
                        })
                        .when(self.docks.side == Side::Modules, |s| {
                            s.child(
                                div()
                                    .pr_2()
                                    .text_size(px(12.))
                                    .text_color(rgb(t.faint))
                                    .child(format!(
                                        "{} · {}",
                                        modules::edition(),
                                        env!("CARGO_PKG_VERSION")
                                    )),
                            )
                        })
                        .when(self.docks.side == Side::Memory, |s| {
                            s.child(self.tool("memory", Icon::RefreshCw, false, cx))
                        })
                        .when(self.docks.side == Side::Git, |s| {
                            s.child(self.tool("refresh", Icon::RefreshCw, false, cx))
                        })
                        .child(self.tool("sidebar", Icon::X, false, cx)),
                )
            });
        let section = match self.docks.side {
            Side::Files => self.files(cx),
            Side::Modules => self.module_panel(cx).into_any_element(),
            Side::Memory => self.memory_panel(cx).into_any_element(),
            Side::Review => self.review_panel(cx).into_any_element(),
            Side::Remote => self.remote_panel(cx).into_any_element(),
            Side::History => self.commit_history(cx).into_any_element(),
            Side::Git => self.repositories(cx),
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
    fn no_repositories(&self, cx: &Context<Self>) -> AnyElement {
        let t = self.theme;
        if self.roots.iter().any(|p| ws::remote(p)) {
            return div()
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_color(rgb(t.muted))
                        .text_size(px(13.))
                        .child(self.tr("Remote Git may need a separate login.")),
                )
                .child(
                    row()
                        .id("git-remote")
                        .px_2()
                        .h(px(32.))
                        .gap_2()
                        .rounded(px(5.))
                        .bg(rgb(t.active))
                        .text_color(rgb(t.link))
                        .cursor_pointer()
                        .hover(move |s| s.bg(rgb(t.hover)))
                        .child(icon(Icon::Server, 15.))
                        .child(self.tr("Remote workspaces"))
                        .on_click(cx.listener(|v, _, w, cx| v.command("remote", w, cx))),
                )
                .into_any_element();
        }
        div()
            .flex()
            .flex_col()
            .items_start()
            .px_2()
            .py_3()
            .gap_2()
            .text_color(rgb(t.muted))
            .text_size(px(13.))
            .child(self.tr(if self.roots.is_empty() {
                "Open a Git folder to view changes and history."
            } else {
                "No Git repository in the open folders."
            }))
            .child(self.text_tool(
                "folder",
                if self.roots.is_empty() {
                    "Open folder"
                } else {
                    "Add folder"
                },
                Icon::FolderOpen,
                false,
                cx,
            ))
            .into_any_element()
    }
    fn repositories(&self, cx: &Context<Self>) -> AnyElement {
        let t = self.theme;
        let count: usize = self.repos.values().map(|repo| 1 + repo.files().len()).sum();
        if count == 0 {
            return self.no_repositories(cx);
        }
        uniform_list(
            "repo-list",
            count,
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
                                            v.root_label(&repo.root),
                                            repo.branch
                                        )
                                    }
                                    _ => {
                                        format!("{}  /  {}", v.root_label(&repo.root), repo.branch)
                                    }
                                },
                            ),
                            Some(repo) => {
                                let index = i - first - 1;
                                let (path, status) = &repo.files()[index];
                                let name = path.strip_prefix(&repo.root).unwrap_or(path);
                                let (working, staged) = repo.comparisons(index);
                                let badge = if status == "?" {
                                    v.tr("New")
                                } else {
                                    status.as_str()
                                };
                                (
                                    Some((path.clone(), working, staged, status.contains('D'))),
                                    format!("{badge}   {}", name.display()),
                                )
                            }
                        };
                        let root = repos.peek().filter(|_| first == i).map(|r| r.root.clone());
                        let heading = root.is_some();
                        row()
                            .id(("git-item", i))
                            .w(px((v.docks.frame.left - 12.).max(120.)))
                            .h(px(28.))
                            .text_size(px(13.))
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
                            .when(heading, |s| {
                                s.child(
                                    row()
                                        .gap_1()
                                        .text_size(px(12.))
                                        .text_color(rgb(t.muted))
                                        .child(icon(Icon::History, 14.))
                                        .child(v.tr("History")),
                                )
                            })
                            .when_some(file, |d, (file, working, index, deleted)| {
                                let diff = file.clone();
                                let staged = file.clone();
                                let local = file.is_absolute();
                                d.when(local && working, |d| {
                                    d.child(
                                        action(
                                            "changes",
                                            Icon::FileDiff,
                                            &v.hint("git-diff", "Working changes"),
                                            t,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |v, _, _, cx| {
                                                cx.stop_propagation();
                                                v.inspection(diff.clone(), ws::GitView::Changes)
                                            }),
                                        ),
                                    )
                                })
                                .when(local && index, |d| {
                                    d.child(
                                        action(
                                            "staged",
                                            Icon::Layers,
                                            &v.hint("git-staged", "Staged changes"),
                                            t,
                                            false,
                                        )
                                        .on_click(
                                            cx.listener(move |v, _, _, cx| {
                                                cx.stop_propagation();
                                                v.inspection(staged.clone(), ws::GitView::Staged)
                                            }),
                                        ),
                                    )
                                })
                                .cursor_pointer()
                                .hover(move |d| d.bg(rgb(t.hover)))
                                .on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        if deleted && local {
                                            v.inspection(
                                                file.clone(),
                                                if working {
                                                    ws::GitView::Changes
                                                } else {
                                                    ws::GitView::Staged
                                                },
                                            )
                                        } else {
                                            v.open(file.clone(), None, false, false);
                                        }
                                        cx.notify()
                                    },
                                ))
                            })
                    })
                    .collect()
            }),
        )
        .flex_1()
        .into_any_element()
    }
}
