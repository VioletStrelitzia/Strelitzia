//! Files, commands and examples share a single search field. Switching
//! categories preserves the input and cancels any former directory scan.
use super::*;
const CATEGORIES: &[(Kind, &str, Icon)] = &[
    (Kind::Quick, "Files", Icon::Files),
    (Kind::Commands, "Commands", Icon::Command),
    (Kind::Workspaces, "Recent workspaces", Icon::History),
    (Kind::Examples, "Examples", Icon::BookOpen),
];

impl Kind {
    pub(crate) fn switchable(self) -> bool {
        CATEGORIES.iter().any(|row| row.0 == self)
    }
}
impl Palette {
    pub(crate) fn category(&self) -> Kind {
        if self.kind == Kind::Quick && self.fields[0].text().chars().next() == Some('>') {
            Kind::Commands
        } else {
            self.kind
        }
    }
}
impl Violet {
    pub(crate) fn cycle_category(&mut self, previous: bool, cx: &mut Context<Self>) {
        let Some(p) = &self.palette else { return };
        let Some(i) = CATEGORIES
            .iter()
            .position(|(kind, ..)| *kind == p.category())
        else {
            return;
        };
        let n = CATEGORIES.len();
        self.change_category(CATEGORIES[(i + if previous { n - 1 } else { 1 }) % n].0, cx);
    }
    fn change_category(&mut self, kind: Kind, cx: &mut Context<Self>) {
        let Some(p) = self.palette.as_mut().filter(|p| p.kind.switchable()) else {
            return;
        };
        let q = p.query();
        let q = if matches!(p.kind, Kind::Quick | Kind::Commands) {
            q.trim_start_matches('>').trim_start()
        } else {
            &q
        };
        self.ime = None;
        p.kind = kind;
        p.fields[0] = Buffer::new(Rope::from_str(q));
        p.sel[0] = Selection {
            anchor: 0,
            head: q.len(),
        };
        self.update_query(cx);
        cx.notify()
    }
    pub(super) fn picker_tabs(&self, p: &Palette, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let mode = p.category();
        let narrow = self.docks.frame.width < 620.;
        row()
            .px_1()
            .gap_1()
            .h(px(36.))
            .children(
                CATEGORIES
                    .iter()
                    .enumerate()
                    .map(|(i, &(kind, label, sym))| {
                        let selected = mode == kind;
                        let label = if narrow && kind == Kind::Workspaces {
                            "Recent"
                        } else {
                            label
                        };
                        row()
                            .id(("category", i))
                            .cursor_pointer()
                            .h(px(26.))
                            .px_2()
                            .gap_1()
                            .rounded(px(4.))
                            .text_size(px(13.))
                            .text_color(rgb(if selected { t.link } else { t.muted }))
                            .when(selected, |s| s.bg(rgb(t.active)))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .when(!narrow || self.chinese(), |s| s.child(icon(sym, 14.)))
                            .child(self.tr(label))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                v.change_category(kind, cx);
                                w.notify_text_input_changed(&v.focus);
                            }))
                    }),
            )
    }

    pub(super) fn picker_empty(&self, p: &Palette, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let blank = p.query().trim().is_empty();
        let message = match p.category() {
            Kind::Workspaces if self.navigation.recent_roots.is_empty() => "No recent folders yet",
            Kind::Workspaces => "No matching folders",
            Kind::Quick if self.roots.is_empty() => "Open a folder to search its files",
            Kind::Quick if blank => "Start typing a file name or path",
            Kind::Quick => "No matching files",
            Kind::Commands => "No matching commands",
            Kind::Examples => "No matching examples",
            _ => "No matches",
        };
        let files = matches!(p.category(), Kind::Quick | Kind::Workspaces);
        div()
            .flex()
            .flex_col()
            .items_center()
            .py_4()
            .gap_2()
            .text_color(rgb(t.faint))
            .text_size(px(13.))
            .child(self.tr(message))
            .when(files, |s| {
                s.child(
                    row()
                        .gap_2()
                        .child(self.text_tool("folder", "Open folder", Icon::FolderOpen, false, cx))
                        .child(self.text_tool("open", "Open file", Icon::File, false, cx)),
                )
            })
    }

    pub(super) fn picker_hint(&self, p: &Palette) -> Div {
        let t = self.theme;
        let hint = match p.category() {
            Kind::Quick => "Type a name or path · Alt+Enter opens to the side",
            Kind::Examples => "Try editing, running code and taking reading notes",
            Kind::Commands => "Search by action or shortcut",
            _ => "Open a recent folder",
        };
        row()
            .pt_1()
            .h(px(30.))
            .px_2()
            .gap_3()
            .text_size(px(12.))
            .text_color(rgb(t.faint))
            .border_t_1()
            .border_color(rgb(t.line))
            .child(space().truncate().child(self.tr(hint)))
            .child(self.tr("Tab switches category"))
    }
}
