use super::*;
use violet_modules::{Kind as Module, Status};
impl Violet {
    fn package_controls(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut area = div().flex().flex_col().gap_1().px_1();
        let Some(package) = &self.modules.package else {
            return area.child(
                row()
                    .gap_1()
                    .child(
                        row()
                            .id("package-open")
                            .gap_2()
                            .h(px(28.))
                            .px_2()
                            .rounded(px(5.))
                            .cursor_pointer()
                            .text_color(rgb(t.link))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(icon(Icon::FolderOpen, 15.))
                            .child(self.tr("Open offline package"))
                            .on_click(cx.listener(|v, _, _, cx| v.pick_package(cx))),
                    )
                    .child(space())
                    .child(
                        action(
                            "refresh-tools",
                            Icon::RefreshCw,
                            self.tr("Refresh tools"),
                            t,
                            false,
                        )
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.scan_tools();
                            cx.notify();
                        })),
                    ),
            );
        };
        let (name, action_name) = match package {
            modules::Package::Single(kind, _) => (
                kind.runner().map_or_else(
                    || {
                        self.tr(if *kind == Module::Ssh {
                            "SSH / SFTP"
                        } else {
                            "Trajectory"
                        })
                    },
                    |r| r.label,
                ),
                "Install",
            ),
            modules::Package::Languages => ("runners.zip", "Install missing"),
        };
        area = area.bg(rgb(t.raised)).rounded(px(5.)).p_2().child(
            row()
                .gap_1()
                .child(icon(Icon::Check, 14.).text_color(rgb(t.success)))
                .child(self.tr("Verified"))
                .child(name)
                .child(space())
                .child(
                    action("cancel-package", Icon::X, self.tr("Cancel"), t, false).on_click(
                        cx.listener(|v, _, _, cx| {
                            v.modules.package = None;
                            cx.notify();
                        }),
                    ),
                ),
        );
        if let modules::Package::Single(_, path) = package {
            area = area.child(
                div()
                    .text_color(rgb(t.faint))
                    .text_size(px(12.))
                    .truncate()
                    .child(filename(path)),
            );
        } else {
            area = area.child(
                div()
                    .text_color(rgb(t.faint))
                    .text_size(px(12.))
                    .child(self.tr(
                    "Install missing languages or choose one below. Disabled languages stay off.",
                )),
            );
        }
        area.child(
            row()
                .id("install-package")
                .h(px(29.))
                .gap_1()
                .justify_center()
                .rounded(px(4.))
                .bg(rgb(t.active))
                .text_color(rgb(t.link))
                .cursor_pointer()
                .hover(move |s| s.bg(rgb(t.hover)))
                .child(icon(Icon::Plus, 14.))
                .child(self.tr(action_name))
                .on_click(cx.listener(|v, _, _, cx| v.accept_package(cx))),
        )
    }
    fn language_modules(&self, mut panel: Div, cx: &Context<Self>) -> Div {
        let t = self.theme;
        panel = panel.child(row().gap_2().px_1().pt_1().child(icon(Icon::Play, 14.))
            .child(self.tr("Run code")).child(space()).child(self.keys_label("run-file")))
            .child(div().px_1().text_size(px(12.)).text_color(rgb(t.muted))
                .child(self.tr("Language modules are included. Install the compiler or runtime separately on PATH.")));
        let Some(info) = self.modules.inventory.as_ref() else {
            return panel.child("…");
        };
        let current = self.runner().map(|r| r.kind);
        let catalog = violet_modules::runners::CATALOG
            .iter()
            .zip(info.entries.iter());
        for (runner, entry) in catalog
            .clone()
            .filter(|(r, _)| Some(r.kind) == current)
            .chain(catalog.filter(|(r, _)| Some(r.kind) != current))
        {
            let kind = runner.kind;
            let installed = matches!(entry.state, Status::Installed | Status::Disabled);
            let enabled = entry.state == Status::Installed;
            let label = self.tr(if !installed {
                "Install"
            } else if enabled {
                "Disable"
            } else {
                "Enable"
            });
            let toggle = row()
                .id("runner-toggle")
                .px_2()
                .h(px(25.))
                .gap_1()
                .cursor_pointer()
                .rounded(px(4.))
                .text_size(px(12.))
                .text_color(rgb(if enabled { t.muted } else { t.link }))
                .hover(move |s| s.bg(rgb(t.hover)))
                .child(icon(if installed { Icon::Power } else { Icon::Plus }, 13.))
                .child(label)
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.change_module(
                        kind,
                        if installed {
                            modules::Action::Enable(!enabled)
                        } else {
                            modules::Action::Bundled
                        },
                        cx,
                    )
                }));
            let hint = entry.tool.as_ref().map_or_else(
                || format!("{} · {}", runner.tools, self.tr("Not found on PATH")),
                |p| ws::display_path(p),
            );
            let state = self.tr(if enabled {
                "Enabled"
            } else if installed {
                "Disabled"
            } else {
                "Not installed"
            });
            let status = if let Some(p) = &entry.tool {
                if self.chinese() {
                    format!("已找到 {} · 需 {}", filename(p), runner.tools)
                } else {
                    format!("{} on PATH · needs {}", filename(p), runner.tools)
                }
            } else {
                format!("{} · {}", self.tr("Missing tool"), runner.tools)
            };
            panel = panel.child(
                row()
                    .id(kind.name())
                    .gap_1()
                    .px_2()
                    .h(px(46.))
                    .rounded(px(5.))
                    .bg(rgb(t.raised))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .flex_1()
                            .child(
                                row().gap_2().child(runner.label).child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(rgb(if enabled { t.success } else { t.faint }))
                                        .child(state),
                                ),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(rgb(if entry.tool.is_some() {
                                        t.faint
                                    } else {
                                        t.warning
                                    }))
                                    .child(status),
                            ),
                    )
                    .tooltip(move |_, cx| cx.new(|_| Tip(hint.clone(), t)).into())
                    .when(
                        !self.modules.busy && entry.state != Status::Unavailable,
                        |d| {
                            d.child(toggle).child(
                                action(
                                    "runner-file",
                                    if installed {
                                        Icon::Trash2
                                    } else {
                                        Icon::FolderOpen
                                    },
                                    self.tr(if installed {
                                        "Uninstall"
                                    } else {
                                        "Choose module"
                                    }),
                                    t,
                                    false,
                                )
                                .on_click(cx.listener(
                                    move |v, _, _, cx| {
                                        if installed {
                                            v.change_module(kind, modules::Action::Remove, cx)
                                        } else {
                                            v.pick_module(kind, cx)
                                        }
                                    },
                                )),
                            )
                        },
                    ),
            );
        }
        panel
    }
    pub(super) fn module_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let full = cfg!(feature = "full");
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .text_size(px(13.))
            .child(self.package_controls(cx));
        for (kind, title, symbol, command) in [
            (
                Module::Trajectory,
                "Trajectory",
                Icon::Route,
                "install-trajectory",
            ),
            (Module::Ssh, "SSH / SFTP", Icon::Server, "install-ssh"),
        ] {
            let state = self
                .modules
                .inventory
                .as_ref()
                .map_or(Status::Unavailable, |i| {
                    i.native[usize::from(kind == Module::Ssh)]
                });
            let mut top = row()
                .gap_2()
                .h(px(30.))
                .child(icon(symbol, 15.))
                .child(self.tr(title))
                .child(space())
                .child(
                    div()
                        .text_color(rgb(t.link))
                        .text_size(px(12.))
                        .child(self.tr(modules::state_label(kind, state))),
                );
            if !full && !self.modules.busy && state != Status::Unavailable {
                let remove = matches!(
                    state,
                    Status::Active | Status::Installed | Status::Disabled | Status::Disabling
                );
                if remove {
                    let enable = matches!(state, Status::Disabled | Status::Disabling);
                    top = top.child(
                        action(
                            "enable-module",
                            Icon::Power,
                            self.tr(if enable { "Enable" } else { "Disable" }),
                            t,
                            !enable,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            v.change_module(kind, modules::Action::Enable(enable), cx)
                        })),
                    );
                }
                top = top.child(
                    action(
                        if remove {
                            "remove-module"
                        } else {
                            "pick-module"
                        },
                        if remove {
                            Icon::Trash2
                        } else {
                            Icon::FolderOpen
                        },
                        self.tr(if remove { "Uninstall" } else { "Choose module" }),
                        t,
                        false,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if remove {
                            v.change_module(kind, modules::Action::Remove, cx)
                        } else {
                            v.pick_module(kind, cx)
                        }
                    })),
                );
                if !remove {
                    top = top.child(self.tool(command, Icon::Clipboard, false, cx));
                }
            }
            panel = panel.child(
                div()
                    .id(kind.name())
                    .px_2()
                    .py_1()
                    .rounded(px(6.))
                    .bg(rgb(t.raised))
                    .child(top),
            );
        }
        let info = if full {
            "Trajectory and SSH are built in."
        } else {
            "Select the matching local .vmod file or paste its full path. Loaded modules are removed on restart."
        };
        panel = panel
            .child(
                div()
                    .px_1()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(self.tr(info)),
            )
            .child(
                div()
                    .px_1()
                    .text_color(rgb(t.accent))
                    .text_size(px(12.))
                    .child(if self.modules.busy {
                        "…".into()
                    } else {
                        self.tr(&self.modules.note).to_owned()
                    }),
            );
        let panel = self.language_modules(panel, cx);
        div().flex_1().min_h_0().child(
            div()
                .id("module-list")
                .size_full()
                .overflow_y_scroll()
                .child(panel),
        )
    }
}
