use super::*;
use violet_modules::{Kind as Module, Status};
impl Violet {
    fn language_modules(&self, mut panel: Div, cx: &Context<Self>) -> Div {
        let t = self.theme;
        panel = panel
            .child(
                row()
                    .gap_2()
                    .px_1()
                    .pt_2()
                    .child(icon(Icon::Play, 14.))
                    .child(self.tr("Run code"))
                    .child(space())
                    .child(self.keys_label("run-file")),
            )
            .child(
                div()
                    .px_1()
                    .text_size(px(12.))
                    .text_color(rgb(t.muted))
                    .child(self.tr(
                        "Install languages individually. Runtimes and compilers use your PATH.",
                    )),
            );
        for (runner, &state) in violet_modules::runners::CATALOG
            .iter()
            .zip(self.modules.runners())
        {
            let kind = runner.kind;
            let installed = matches!(state, Status::Installed | Status::Disabled);
            let enabled = state == Status::Installed;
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
                .text_color(rgb(if enabled { t.success } else { t.link }))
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
            panel = panel.child(
                row()
                    .id(kind.name())
                    .gap_1()
                    .px_2()
                    .h(px(38.))
                    .rounded(px(5.))
                    .bg(rgb(t.raised))
                    .child(runner.label)
                    .child(
                        space()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(rgb(t.faint))
                            .child(runner.tools),
                    )
                    .when(!self.modules.busy && state != Status::Unavailable, |d| {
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
                    }),
            );
        }
        panel
    }
    pub(super) fn module_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let full = cfg!(feature = "full");
        let mut panel = div().flex().flex_col().gap_2().p_2().text_size(px(13.));
        for (kind, title, symbol, command) in [
            (
                Module::Trajectory,
                "Trajectory",
                Icon::Route,
                "install-trajectory",
            ),
            (Module::Ssh, "SSH / SFTP", Icon::Server, "install-ssh"),
        ] {
            let state = violet_modules::status(kind);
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
                        .child(self.tr(modules::label(kind))),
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
