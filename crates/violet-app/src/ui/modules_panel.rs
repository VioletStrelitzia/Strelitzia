use super::*;
use violet_modules::{Kind as Module, Status};
impl Violet {
    pub(super) fn module_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let full = cfg!(feature = "full");
        let mut panel = div().flex().flex_col().gap_2().p_2().child(
            row()
                .gap_2()
                .child(icon(Icon::Package, 17.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.tr("Offline modules")),
                )
                .child(space())
                .child(
                    div()
                        .text_color(rgb(t.faint))
                        .text_size(px(12.))
                        .child(modules::edition()),
                ),
        );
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
            "This version includes both modules."
        } else {
            "Select the matching local .vmod file or paste its full path. Loaded modules are removed on restart."
        };
        panel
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
            )
    }
}
