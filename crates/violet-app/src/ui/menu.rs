//! App, document and tab actions share one focus model. A tab target is never inferred
//! from the active pane or its position in the (reorderable) strip.
use super::*;
use commands::Group;
mod editor;
enum Target {
    App,
    Tab(PathBuf, Option<u64>),
    Editor {
        index: usize,
        version: ws::review::Version,
    },
}
use gpui::{ClipboardItem, ScrollStrategy};

const SECTIONS: [(Group, &str); 5] = [
    (Group::File, "File"),
    (Group::Edit, "Edit"),
    (Group::View, "View"),
    (Group::Workspace, "Workspace"),
    (Group::Help, "Help"),
];

pub(crate) struct Popup {
    pub position: Point<Pixels>,
    target: Target,
    group: Group,
    selected: Option<usize>,
    scroll: UniformListScrollHandle,
}
#[derive(Clone, Copy)]
struct Entry {
    id: &'static str,
    label: &'static str,
    icon: Icon,
    key: &'static str,
    divider: bool,
}
impl Violet {
    pub(crate) fn show_app_menu(&mut self, group: Group, cx: &mut Context<Self>) {
        self.dismiss();
        self.popup = Some(Popup {
            position: point(px(6.), px(36.)),
            group,
            target: Target::App,
            selected: None,
            scroll: Default::default(),
        });
        cx.notify()
    }
    pub(super) fn tab_menu(
        &mut self,
        path: PathBuf,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.dismiss();
        self.drag = None;
        let generation = self.docs.get(&path).map(|d| d.generation);
        self.popup = Some(Popup {
            position,
            target: Target::Tab(path, generation),
            group: Group::File,
            selected: None,
            scroll: Default::default(),
        });
        cx.stop_propagation();
        cx.notify()
    }
    fn popup_items(&self, menu: &Popup) -> Vec<Entry> {
        if let Target::Editor { index, version } = menu.target {
            return if self.editor_current(index, version) {
                self.editor_entries()
            } else {
                Vec::new()
            };
        }
        let Target::Tab(path, _) = &menu.target else {
            return COMMANDS
                .iter()
                .filter(|s| s.group == menu.group && s.id != "menu" && s.available(self))
                .map(|s| Entry {
                    id: s.id,
                    label: s.visible_label(self),
                    icon: s.icon,
                    key: s.id,
                    divider: false,
                })
                .collect();
        };
        let pinned = self.navigation.pins.contains(path);
        let mut items = Vec::new();
        let mut add = |id, label, icon, key, divider| {
            items.push(Entry {
                id,
                label,
                icon,
                key,
                divider,
            })
        };
        add(
            "pin",
            if pinned { "Unpin tab" } else { "Pin tab" },
            if pinned { Icon::PinOff } else { Icon::Pin },
            "pin",
            false,
        );
        if self.preview.as_ref() == Some(path) {
            add("keep", "Keep open", Icon::FileCheck, "", false);
        }
        add("split", "Open to the side", Icon::Columns2, "split", true);
        if !untitled(path) && !compare::virtual_file(path) && !log_view::is_log(path) {
            add("copy", "Copy path", Icon::Copy, "", true);
            add("reveal", "Reveal in file tree", Icon::FolderOpen, "", false);
        }
        add("name", "Copy file name", Icon::FileText, "", false);
        add("close", "Close tab", Icon::X, "close", true);
        if self.tabs.len() > 1 {
            add("others", "Close other tabs", Icon::PanelRight, "", false);
            if self.tabs.last() != Some(path) {
                add(
                    "right",
                    "Close tabs to the right",
                    Icon::ArrowRight,
                    "",
                    false,
                );
            }
        }
        add("clean", "Close saved tabs", Icon::FileCheck, "", false);
        if !self.navigation.closed.is_empty() {
            add("reopen", "Reopen closed tab", Icon::History, "reopen", true);
        }
        items
    }
    fn perform_menu(&mut self, item: Entry, w: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.popup.take() else {
            return;
        };
        if let Target::Editor { index, version } = menu.target {
            if self.editor_current(index, version) {
                self.perform_editor_action(item, w, cx);
            } else {
                self.message = "Document changed".into();
            }
            cx.notify();
            return;
        }
        let Target::Tab(path, gen_id) = menu.target else {
            if commands::spec(item.id).is_some_and(|s| s.available(self)) {
                self.command(item.id, w, cx)
            }
            return;
        };
        if !self.tabs.contains(&path)
            || gen_id.is_some_and(|g| self.docs.get(&path).is_none_or(|d| d.generation != g))
        {
            cx.notify();
            return;
        }
        match item.id {
            "pin" => self.pin_tab(path),
            "keep" if self.preview.as_ref() == Some(&path) => self.preview = None,
            "split" => self.open_resolved(path, None, true, false),
            "copy" => cx.write_to_clipboard(ClipboardItem::new_string(ws::display_path(&path))),
            "name" => cx.write_to_clipboard(ClipboardItem::new_string(self.tab_title(&path))),
            "reveal" => self.reveal_tab(path),
            "close" => self.close(&path, false),
            "others" | "right" | "clean" => self.close_group(&path, item.id),
            "reopen" => self.reopen_closed(),
            _ => {}
        }
        cx.notify()
    }
    pub(crate) fn popup_key(&mut self, key: &str, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(menu) = &self.popup else {
            return false;
        };
        let entries = self.popup_items(menu);
        let n = entries.len();
        let ix = menu.selected;
        match key {
            "up" | "down" if n > 0 => {
                let next = if key == "down" {
                    ix.map_or(0, |i| (i + 1) % n)
                } else {
                    (ix.unwrap_or(0) + n - 1) % n
                };
                menu.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                self.popup.as_mut().unwrap().selected = Some(next)
            }
            "left" | "right" if matches!(menu.target, Target::App) => {
                let i = SECTIONS
                    .iter()
                    .position(|pair| pair.0 == menu.group)
                    .unwrap_or(0);
                self.show_app_menu(SECTIONS[(i + if key == "left" { 4 } else { 1 }) % 5].0, cx);
            }
            "enter" => {
                if let Some(e) = ix.and_then(|i| entries.get(i)) {
                    self.perform_menu(*e, w, cx)
                }
            }
            "escape" => self.popup = None,
            _ => {}
        }
        cx.notify();
        true
    }
    pub(super) fn menu_overlay(&self, menu: &Popup, w: &Window, cx: &Context<Self>) -> Div {
        let t = self.theme;
        let app = matches!(menu.target, Target::App);
        let entries = self.popup_items(menu);
        let no_items = entries.is_empty();
        let mut menu_width: f32 = if app { 420. } else { 305. };
        menu_width = menu_width.min(f32::from(w.viewport_size().width) - 12.);
        let offset = if app { 38. } else { 0. };
        let height = (entries.len().max(1) as f32 * 30.)
            .min(f32::from(w.viewport_size().height) - offset - 24.);
        let x = menu
            .position
            .x
            .min(w.viewport_size().width - px(menu_width + 6.))
            .max(px(4.));
        let y = menu
            .position
            .y
            .min(w.viewport_size().height - px(height + offset + 16.))
            .max(px(4.));
        let mut panel = div()
            .absolute()
            .top(y)
            .left(x)
            .w(px(menu_width))
            .p_1()
            .rounded(px(7.))
            .border_1()
            .border_color(rgb(t.line))
            .shadow_lg()
            .bg(rgb(t.raised))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        if app {
            let tabs = SECTIONS.iter().enumerate().map(|(i, &(group, label))| {
                row()
                    .id(("menu-group", i))
                    .h(px(28.))
                    .px_2()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(group == menu.group, |d| {
                        d.bg(rgb(t.active)).text_color(rgb(t.link))
                    })
                    .hover(move |s| s.bg(rgb(t.hover)))
                    .child(self.tr(label))
                    .on_click(cx.listener(move |v, _, _, cx| v.show_app_menu(group, cx)))
            });
            panel = panel.child(
                row()
                    .h(px(38.))
                    .gap_1()
                    .px_1()
                    .text_size(px(13.))
                    .children(tabs),
            );
        }
        if no_items {
            panel = panel.child(
                row()
                    .h(px(30.))
                    .px_2()
                    .text_size(px(13.))
                    .text_color(rgb(t.faint))
                    .child(self.tr(if app {
                        "Open a document to use these actions."
                    } else {
                        "Document changed"
                    })),
            );
        }
        let selected = menu.selected;
        let list = uniform_list(
            "menu-items",
            entries.len(),
            cx.processor(move |v, range: Range<usize>, _, cx| {
                range
                    .map(|i| {
                        let item = entries[i];
                        let label = v.tr(item.label);
                        row()
                            .id(("menu-item", i))
                            .h(px(30.))
                            .w_full()
                            .px_2()
                            .gap_2()
                            .cursor_pointer()
                            .text_size(px(13.))
                            .text_color(rgb(t.text))
                            .rounded(px(4.))
                            .when(item.divider, |d| d.border_t_1().border_color(rgb(t.line)))
                            .when(selected == Some(i), |d| d.bg(rgb(t.selected)))
                            .hover(move |s| s.bg(rgb(t.hover)))
                            .child(icon(item.icon, 15.).text_color(rgb(t.muted)))
                            .child(space().truncate().child(label))
                            .when(!item.key.is_empty(), |d| {
                                d.child(div().text_size(px(11.)).text_color(rgb(t.faint)).child(
                                    match item.key {
                                        "Enter" | "Ctrl+Enter" => item.key.to_owned(),
                                        id => v.keys_label(id),
                                    },
                                ))
                            })
                            .on_click(cx.listener(move |v, _, w, cx| v.perform_menu(item, w, cx)))
                    })
                    .collect()
            }),
        )
        .track_scroll(&menu.scroll)
        .w_full()
        .h(px(height));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, _, cx| {
                    v.popup = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, _, _, cx| {
                    v.popup = None;
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(panel.when(!no_items, |d| d.child(list)))
    }
}
