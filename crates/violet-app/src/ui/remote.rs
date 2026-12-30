//! Remote panel, connection editor and the OpenSSH prompt surface.
use super::*;
use crate::remote::{Attempt, askpass::Question};
use violet_modules::{Kind as Module, Status};

impl Violet {
    fn ssh_button(&self, id: &'static str, label: &'static str, primary: bool) -> Stateful<Div> {
        let t = self.theme;
        row()
            .id(id)
            .px_3()
            .h(px(31.))
            .justify_center()
            .rounded(px(5.))
            .cursor_pointer()
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(if primary { t.paper } else { t.text }))
            .bg(rgb(if primary { t.link } else { t.raised }))
            .hover(move |d| d.bg(rgb(if primary { t.text } else { t.hover })))
            .child(self.tr(label))
    }
    pub(super) fn remote_panel(&self, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut body = div().flex().flex_col().gap_2().p_2().text_size(px(13.));
        if !modules::available(Module::Ssh) {
            let disabled = violet_modules::status(Module::Ssh) == Status::Disabled;
            return body
                .child(icon(Icon::Package, 20.).text_color(rgb(t.link)))
                .child(div().text_color(rgb(t.muted)).child(self.tr(if disabled {
                    "The SSH module is disabled."
                } else {
                    "To connect, install the matching SSH module for Strelitzia Lite."
                })))
                .child(
                    self.ssh_button(
                        "pick-ssh",
                        if disabled { "Enable" } else { "Choose module" },
                        true,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if disabled {
                            v.change_module(Module::Ssh, modules::Action::Enable(true), cx)
                        } else {
                            v.pick_module(Module::Ssh, cx)
                        }
                    })),
                )
                .child(
                    self.ssh_button("ssh-from-path", "Install from path…", false)
                        .on_click(cx.listener(|v, _, w, cx| v.command("install-ssh", w, cx))),
                )
                .when(!self.remote.note.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(t.warning))
                            .child(self.tr(&self.remote.note).to_owned()),
                    )
                })
                .child(
                    self.ssh_button("manage-ssh", "Offline modules", false)
                        .on_click(cx.listener(|v, _, w, cx| v.command("modules", w, cx))),
                );
        }
        let tip = self.hint("ssh", "Connect via SSH");
        body = body.child(
            row()
                .id("new-ssh")
                .px_2()
                .h(px(34.))
                .gap_2()
                .rounded(px(5.))
                .cursor_pointer()
                .bg(rgb(t.active))
                .text_color(rgb(t.link))
                .hover(move |d| d.bg(rgb(t.hover)))
                .child(icon(Icon::Plus, 15.))
                .child(self.tr("New SSH connection"))
                .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into())
                .on_click(cx.listener(|v, _, w, cx| v.command("ssh", w, cx))),
        );
        let mut seen = HashSet::new();
        let paths = self
            .roots
            .iter()
            .filter(|p| ws::remote(p))
            .chain(self.remote.detached.values());
        for (i, path) in paths.enumerate() {
            let Some(host) = ws::host(path) else { continue };
            let first = seen.insert(host);
            let detached = self.remote.detached.contains_key(host);
            let offline = self.remote.lost.contains(host);
            let server = host.to_string();
            let target = path.clone();
            let repo = path.clone();
            let address = ws::display_path(path);
            let directory = address
                .strip_prefix("ssh://")
                .and_then(|uri| uri.strip_prefix(host))
                .unwrap_or("/")
                .to_owned();
            let caption = if offline { "Reconnect" } else { "Disconnect" };
            body = body.child(
                div()
                    .id(("root-ssh", i))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_1()
                    .py_1()
                    .when(first, |d| {
                        d.child(
                            row()
                                .gap_2()
                                .child(icon(Icon::Server, 15.).text_color(rgb(if offline {
                                    t.warning
                                } else {
                                    t.success
                                })))
                                .child(space().truncate().child(server.clone()))
                                .child(
                                    action(
                                        "disconnect",
                                        if offline {
                                            Icon::RefreshCw
                                        } else {
                                            Icon::Unplug
                                        },
                                        self.tr(caption),
                                        t,
                                        false,
                                    )
                                    .on_click(cx.listener(
                                        move |v, _, _, cx| {
                                            if offline {
                                                v.remote_form(
                                                    ws::Endpoint::parse(&address).ok(),
                                                    ws::Auth::Auto,
                                                    cx,
                                                )
                                            } else {
                                                v.disconnect_remote(server.clone());
                                                cx.notify()
                                            }
                                        },
                                    )),
                                ),
                        )
                    })
                    .child(
                        row()
                            .gap_1()
                            .child(
                                space()
                                    .id("show-root")
                                    .cursor_pointer()
                                    .truncate()
                                    .text_color(rgb(t.faint))
                                    .child(if detached {
                                        format!("{} · {directory}", self.tr("Restore folder"))
                                    } else {
                                        directory
                                    })
                                    .on_click(cx.listener(move |v, _, _, cx| {
                                        if offline {
                                            v.remote_form(
                                                ws::Endpoint::parse(&ws::display_path(&target))
                                                    .ok(),
                                                ws::Auth::Auto,
                                                cx,
                                            );
                                            return;
                                        }
                                        if detached {
                                            v.add_resolved_root(target.clone())
                                        }
                                        v.tree_focus = Some(target.clone());
                                        v.docks.show(Side::Files);
                                        cx.notify()
                                    })),
                            )
                            .when(!offline, |d| {
                                d.child(
                                    row()
                                        .id("remote-git")
                                        .cursor_pointer()
                                        .gap_1()
                                        .text_size(px(12.))
                                        .text_color(rgb(t.link))
                                        .child(icon(Icon::GitBranch, 13.))
                                        .child(self.tr("Connect Git"))
                                        .on_click(cx.listener(move |v, _, _, cx| {
                                            v.remote_git(repo.clone(), cx)
                                        })),
                                )
                            }),
                    ),
            );
        }
        if !self.remote.note.is_empty() {
            body = body.child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(t.warning))
                    .child(self.tr(&self.remote.note).to_owned()),
            )
        }
        let body = self.recent_connections(body, cx);
        div().flex().flex_col().flex_1().min_h_0().child(
            div()
                .id("remote-scroll")
                .size_full()
                .overflow_y_scroll()
                .child(body),
        )
    }
    fn recent_connections(&self, mut body: Div, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let recents = self.remote.recents();
        body = body.child(
            row()
                .mt_2()
                .pt_2()
                .border_t_1()
                .border_color(rgb(t.line))
                .text_size(px(12.))
                .text_color(rgb(t.faint))
                .child(self.tr("Recent connections"))
                .child(space())
                .when(!recents.is_empty(), |d| {
                    d.child(
                        row()
                            .id("forget-all")
                            .h(px(24.))
                            .text_color(rgb(t.link))
                            .cursor_pointer()
                            .child(self.tr("Clear history"))
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.remote.forget(None);
                                cx.notify()
                            })),
                    )
                }),
        );
        if recents.is_empty() {
            body =
                body.child(div().text_size(px(12.)).text_color(rgb(t.faint)).child(
                    self.tr("Successful connections appear here. Passwords are never saved."),
                ))
        }
        for (i, rec) in recents.iter().enumerate() {
            let Ok(ep) = ws::Endpoint::parse(&rec.uri) else {
                continue;
            };
            let method = rec.auth();
            let uri = rec.uri.clone();
            let dir = ep
                .directory
                .clone()
                .unwrap_or_else(|| self.tr("Home directory").into());
            body = body.child(
                row()
                    .id(("history-ssh", i))
                    .px_1()
                    .gap_2()
                    .rounded(px(5.))
                    .cursor_pointer()
                    .hover(move |d| d.bg(rgb(t.hover)))
                    .child(icon(Icon::Server, 15.).text_color(rgb(t.faint)))
                    .child(
                        space()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .py_1()
                            .child(div().truncate().child(ep.authority()))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .truncate()
                                    .text_color(rgb(t.faint))
                                    .child(dir),
                            ),
                    )
                    .child(
                        action("forget", Icon::X, self.tr("Forget connection"), t, false).on_click(
                            cx.listener(move |v, _, _, cx| {
                                cx.stop_propagation();
                                v.remote.forget(Some(i));
                                cx.notify()
                            }),
                        ),
                    )
                    .tooltip(move |_, cx| cx.new(|_| Tip(uri.clone(), t)).into())
                    .on_click(
                        cx.listener(move |v, _, _, cx| v.remote_form(Some(ep.clone()), method, cx)),
                    ),
            );
        }
        body
    }
    fn ssh_surface(&self, w: &Window, title: &'static str, child: Div, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let size = w.viewport_size();
        let compact = size.height < px(490.);
        let panel = div()
            .flex()
            .flex_col()
            .bg(rgb(t.paper))
            .border_1()
            .border_color(rgb(t.line))
            .rounded(px(9.))
            .shadow_lg()
            .px(px(22.))
            .py(px(if compact { 8. } else { 18. }))
            .w((size.width - px(22.)).min(px(512.)))
            .max_h(size.height - px(14.))
            .child(
                row()
                    .gap_2()
                    .mb(px(if compact { 3. } else { 15. }))
                    .flex_shrink_0()
                    .child(icon(Icon::Server, 18.).text_color(rgb(t.link)))
                    .child(
                        space()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .child(self.tr(title)),
                    )
                    .child(
                        action("close-ssh", Icon::X, self.tr("Cancel"), t, false)
                            .on_click(cx.listener(|v, _, w, cx| v.dismiss_ssh(w, cx))),
                    ),
            )
            .child(
                div()
                    .id("ssh-dialog")
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(child),
            );
        self.input_surface(div(), cx)
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .items_center()
            .bg(rgba(0x0a0a093e))
            .child(panel)
    }
    fn dismiss_ssh(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.remote.attempt.is_some() {
            self.remote.cancel()
        }
        self.dismiss();
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn cancel_ssh(&self, cx: &Context<Self>) -> Stateful<Div> {
        self.ssh_button("cancel-ssh", "Cancel", false)
            .on_click(cx.listener(|v, _, w, cx| v.dismiss_ssh(w, cx)))
    }
    pub(super) fn ssh_form(&self, p: &Palette, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let compact = w.viewport_size().height < px(490.);
        let mut form = div()
            .flex()
            .flex_col()
            .gap(px(if compact { 4. } else { 12. }))
            .text_size(px(13.));
        for (i, (label, placeholder)) in [
            ("Host or alias", "SSH alias or ssh://user@host:port/path"),
            ("Username", "From SSH config"),
            ("Port", "From SSH config, default 22"),
            ("Directory", "Home directory"),
        ]
        .into_iter()
        .enumerate()
        {
            let empty =
                p.fields[i].text().len_bytes() == 0 && !(p.field == i && self.ime.is_some());
            let field = div()
                .relative()
                .flex_1()
                .h(px(if compact { 32. } else { 36. }))
                .px_2()
                .flex()
                .flex_col()
                .justify_center()
                .overflow_hidden()
                .rounded(px(5.))
                .border_1()
                .border_color(rgb(if p.field == i { t.focus } else { t.line }))
                .bg(rgb(t.panel))
                .when(empty, |d| {
                    d.child(
                        div()
                            .absolute()
                            .left(px(12.))
                            .text_color(rgb(t.faint))
                            .text_size(px(12.))
                            .child(self.tr(placeholder)),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .h(px(30.))
                        .child(self.palette_field(p, i, cx)),
                );
            form = form.child(
                row()
                    .id(("ssh-field", i))
                    .gap_2()
                    .cursor_text()
                    .child(
                        div()
                            .w(px(104.))
                            .text_color(rgb(t.muted))
                            .child(self.tr(label)),
                    )
                    .child(field)
                    .on_click(cx.listener(move |v, _, w, cx| {
                        if let Some(p) = &mut v.palette {
                            p.field = i;
                            v.ime = None;
                            w.notify_text_input_changed(&v.focus);
                            cx.notify()
                        }
                    })),
            );
        }
        let methods = [
            (ws::Auth::Auto, "Automatic"),
            (ws::Auth::Key, "SSH key"),
            (ws::Auth::Password, "Password"),
        ];
        let choices = methods.into_iter().enumerate().map(|(i, (method, label))| {
            let active = self.remote.method == method;
            let title = format!(
                "{}  ·  Alt+↓",
                self.tr(crate::remote::Remote::method_name(method))
            );
            row()
                .id(("auth", i))
                .flex_1()
                .justify_center()
                .h_full()
                .rounded(px(4.))
                .cursor_pointer()
                .text_color(rgb(if active { t.link } else { t.muted }))
                .when(active, |s| s.bg(rgb(t.active)))
                .when(!active, |s| s.hover(move |s| s.bg(rgb(t.hover))))
                .when(active, |s| s.child(icon(Icon::Check, 13.).mr_1()))
                .child(self.tr(label))
                .tooltip(move |_, cx| cx.new(|_| Tip(title.clone(), t)).into())
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.remote.method = method;
                    cx.notify()
                }))
        });
        form = form
            .child(
                row()
                    .gap_2()
                    .child(
                        div()
                            .w(px(104.))
                            .text_color(rgb(t.muted))
                            .child(self.tr("Authentication")),
                    )
                    .child(
                        row()
                            .flex_1()
                            .gap_1()
                            .p(px(2.))
                            .h(px(if compact { 30. } else { 34. }))
                            .rounded(px(5.))
                            .bg(rgb(t.raised))
                            .children(choices),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(if p.note.is_empty() { t.faint } else { t.error }))
                    .child(
                        self.tr(if p.note.is_empty() {
                            "You will be prompted if needed. Passwords are never saved."
                        } else {
                            &p.note
                        })
                        .to_owned(),
                    ),
            )
            .child(
                row()
                    .justify_end()
                    .gap_2()
                    .child(self.cancel_ssh(cx))
                    .child(
                        self.ssh_button("connect-ssh", "Connect", true)
                            .on_click(cx.listener(|v, _, _, cx| v.submit_remote(cx))),
                    ),
            );
        self.ssh_surface(w, "Connect to SSH workspace", form, cx)
    }

    pub(super) fn login_overlay(&self, attempt: &Attempt, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mut body = div().flex().flex_col().gap_3().text_size(px(13.)).child(
            div()
                .font(self.fonts.mono.clone())
                .text_color(rgb(t.focus))
                .child(attempt.endpoint.authority()),
        );
        let mut buttons = row().justify_end().gap_2().child(self.cancel_ssh(cx));
        let title = if let Some(p) = self.remote.prompt.as_ref() {
            let secret = self.remote.needs_secret();
            let title = match p.kind {
                Question::Trust => "Verify the host key",
                Question::Permission => "Confirm SSH request",
                Question::Password => "SSH password",
                Question::Passphrase => "Unlock private key",
                Question::Challenge => "SSH authentication",
            };
            if p.kind == Question::Trust {
                body=body.child(div().text_color(rgb(t.warning)).child(self.tr("Check the fingerprint with the server administrator before trusting this host.")))
            }
            if p.kind == Question::Trust
                && let Some((before, fingerprint)) = p.message.split_once("SHA256:")
            {
                let key = fingerprint.split_whitespace().next().unwrap_or_default();
                let host = before
                    .split_once("host '")
                    .and_then(|(_, s)| s.split_once('\''))
                    .map(|(name, _)| name)
                    .unwrap_or("");
                let algorithm = before
                    .split("key fingerprint")
                    .next()
                    .and_then(|v| v.split_whitespace().last())
                    .unwrap_or_default();
                body = body.child(
                    div()
                        .flex()
                        .flex_col()
                        .p_2()
                        .gap_2()
                        .bg(rgb(t.panel))
                        .rounded(px(4.))
                        .child(format!("{host}  ·  {algorithm}"))
                        .child(
                            div()
                                .font(self.fonts.mono.clone())
                                .text_size(px(13.))
                                .child(format!("SHA256:{key}")),
                        ),
                )
            } else {
                body = body.child(
                    div()
                        .p_2()
                        .bg(rgb(t.panel))
                        .rounded(px(4.))
                        .text_color(rgb(t.muted))
                        .child(p.message.clone()),
                );
            }
            if secret {
                let focus = self.focus.clone();
                let entity = cx.entity();
                let input = canvas(
                    |_, _, _| (),
                    move |bounds, _, w, cx| {
                        w.handle_input(&focus, ElementInputHandler::new(bounds, entity), cx)
                    },
                )
                .absolute()
                .inset_0();
                body = body
                    .child(
                        row()
                            .relative()
                            .h(px(34.))
                            .px_2()
                            .border_1()
                            .border_color(rgb(t.focus))
                            .bg(rgb(t.raised))
                            .rounded(px(4.))
                            .cursor_text()
                            .child(
                                div()
                                    .truncate()
                                    .child("•".repeat(self.remote.typed().min(40))),
                            )
                            .child(div().w(px(1.)).h(px(18.)).bg(rgb(t.link)))
                            .child(input),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(rgb(t.faint))
                            .child(self.tr("Only for this login. Nothing is saved.")),
                    );
            }
            let confirm = if p.kind == Question::Trust {
                "Trust and connect"
            } else if secret {
                "Sign in"
            } else {
                "Confirm"
            };
            buttons = buttons.child(self.ssh_button("answer-ssh", confirm, true).on_click(
                cx.listener(move |v, _, w, cx| {
                    v.remote.respond(!secret);
                    w.notify_text_input_changed(&v.focus);
                    cx.notify()
                }),
            ));
            title
        } else {
            body = body.child(self.tr("Waiting for OpenSSH…"));
            if attempt.git {
                "Connect Git"
            } else {
                "Connecting…"
            }
        };
        if !self.remote.note.is_empty() {
            body = body.child(
                div()
                    .text_color(rgb(t.error))
                    .child(self.tr(&self.remote.note).to_owned()),
            )
        }
        self.ssh_surface(w, title, body.child(buttons), cx)
    }
}
