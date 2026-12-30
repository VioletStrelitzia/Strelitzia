//! Single-purpose forms have a destination and a submit action. They are not
//! result lists: never display the palette's candidate count here.
use super::*;

impl Violet {
    fn prompt_info(&self, p: &Palette) -> Option<(&'static str, Icon, String)> {
        use ws::Action;
        match p.kind {
            Kind::RunInput => Some((
                "Send",
                Icon::CornerDownLeft,
                self.console.as_ref()?.title.clone(),
            )),
            Kind::Entry(action) => {
                let target = p.target.as_ref()?;
                let (label, symbol) = match action {
                    Action::NewFile => ("Create", Icon::FilePlus),
                    Action::NewFolder => ("Create", Icon::FolderPlus),
                    Action::CopyFile => ("Duplicate", Icon::CopyPlus),
                    Action::Rename => ("Rename", Icon::PencilLine),
                    _ => return None,
                };
                Some((label, symbol, ws::display_path(target)))
            }
            Kind::Install(kind) => Some((
                "Install",
                Icon::Package,
                if kind == violet_modules::Kind::Ssh {
                    "SSH".into()
                } else {
                    self.tr("Trajectory").to_owned()
                },
            )),
            Kind::Cell => Some((
                "Go",
                Icon::Locate,
                format!("{}  ·  A1, B2…", self.sheet()?.label()),
            )),
            Kind::ReadingUnit => {
                let (name, count) = self.reading_units()?;
                Some((
                    "Go",
                    Icon::Locate,
                    format!(
                        "{}  ·  {}  1–{count}",
                        self.tab_title(&self.pane().path),
                        self.tr(name)
                    ),
                ))
            }
            Kind::Line if !self.panes.is_empty() => {
                let d = self.current();
                let first = d.first_line() + 1;
                let last = d.first_line() + d.buffer.text().len_lines();
                let kind = if self.data_mode() {
                    "Source line"
                } else {
                    "Line"
                };
                Some((
                    "Go",
                    Icon::Locate,
                    format!(
                        "{}   ·   {}  {first}–{last}",
                        self.tab_title(&self.pane().path),
                        self.tr(kind)
                    ),
                ))
            }
            _ => None,
        }
    }

    pub(super) fn short_prompt(&self, p: &Palette, width: f32, cx: &Context<Self>) -> Option<Div> {
        let (label, symbol, tip) = self.prompt_info(p)?;
        let t = self.theme;
        let shown = if tip.chars().count() > 62 {
            format!(
                "…{}",
                tip.chars()
                    .skip(tip.chars().count() - 61)
                    .collect::<String>()
            )
        } else {
            tip.clone()
        };
        let filled = p.fields[0].text().len_bytes() > 0;
        let cancel =
            |v: &mut Violet, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                v.dismiss();
                cx.notify()
            };
        let panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .w(px((width - 32.).clamp(268., 532.)))
            .bg(rgb(t.paper))
            .shadow_lg()
            .border_1()
            .rounded(px(8.))
            .border_color(rgb(t.line))
            .child(
                row()
                    .gap_2()
                    .child(icon(symbol, 16.).text_color(rgb(t.link)))
                    .child(
                        space()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.tr(p.kind.title())),
                    )
                    .child(
                        action("dismiss-form", Icon::X, self.tr("Cancel"), t, false)
                            .on_click(cx.listener(cancel)),
                    ),
            )
            .child(
                div()
                    .id("form-target")
                    .text_color(rgb(t.muted))
                    .text_size(px(12.))
                    .truncate()
                    .child(shown)
                    .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone(), t)).into()),
            )
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded(px(5.))
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(if p.note.is_empty() { t.focus } else { t.error }))
                    .child(
                        div()
                            .h(px(30.))
                            .w_full()
                            .child(self.palette_field(p, 0, cx)),
                    ),
            )
            .child(
                row()
                    .gap_2()
                    .pt_1()
                    .text_size(px(13.))
                    .child(
                        space()
                            .text_size(px(12.))
                            .text_color(rgb(t.error))
                            .child(self.tr(&p.note).to_owned()),
                    )
                    .child(
                        row()
                            .id("form-cancel")
                            .cursor_pointer()
                            .px_3()
                            .h(px(30.))
                            .rounded(px(5.))
                            .bg(rgb(t.raised))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(self.tr("Cancel"))
                            .on_click(cx.listener(cancel)),
                    )
                    .child(
                        row()
                            .id("form-submit")
                            .px_3()
                            .h(px(30.))
                            .rounded(px(5.))
                            .bg(rgb(t.link))
                            .text_color(rgb(t.paper))
                            .when(filled, |s| {
                                s.cursor_pointer()
                                    .hover(move |s| s.bg(rgb(t.text)))
                                    .on_click(cx.listener(|v, _, w, cx| v.choose(false, w, cx)))
                            })
                            .when(!filled, |s| s.opacity(0.48))
                            .child(self.tr(label)),
                    ),
            )
            .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                v.dismiss();
                cx.notify()
            }));
        Some(
            self.input_surface(div(), cx)
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x08080555))
                .child(panel),
        )
    }
}
