//! Keep command and overlay dispatch separate from text transactions.
use super::*;
use commands::COMMANDS;
use std::borrow::Cow;

pub(super) fn chord(e: &KeyDownEvent) -> Cow<'_, str> {
    let key = e.keystroke.key.as_str();
    let m = e.keystroke.modifiers;
    if !m.control && !m.alt && !m.shift {
        return Cow::Borrowed(key);
    }
    let mut chord = String::with_capacity(key.len() + 15);
    if m.control {
        chord.push_str("ctrl-")
    }
    if m.alt {
        chord.push_str("alt-")
    }
    if m.shift {
        chord.push_str("shift-")
    }
    chord.push_str(key);
    Cow::Owned(chord)
}

impl Violet {
    pub(super) fn binding(&self, chord: &str) -> Option<&'static str> {
        COMMANDS
            .iter()
            .find(|spec| {
                let id = spec.id;
                let default = spec.chord;
                if id == "task"
                    && (self.palette.is_some()
                        || self.data_mode()
                        || self.panes.is_empty()
                        || !markdown(&self.pane().path))
                {
                    return false;
                }
                // XKB returns shifted punctuation without a separate Shift modifier.
                let binding = self.config.keys.get(id).map_or(default, String::as_str);
                binding == chord
                    || matches!(
                        (binding, chord),
                        ("ctrl-shift-\\", "ctrl-|") | ("ctrl-shift-[", "ctrl-{")
                    )
            })
            .map(|item| item.id)
    }
    pub(super) fn modal_key(
        &mut self,
        key: &str,
        shift: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(view) = &mut self.enlarged
            && self.dialog.is_none()
        {
            match key {
                "escape" => self.enlarged = None,
                "+" | "=" => view.zoom(1.25),
                "-" => view.zoom(0.8),
                "0" => view.zoom(0.),
                _ => (),
            }
            cx.notify();
            return true;
        }
        if let Some(menu) = &self.tree_menu {
            let items = self.menu_items(menu);
            let n = items.len();
            let selected = menu.selected;
            match key {
                "up" | "down" => {
                    let i = if key == "up" {
                        (selected.unwrap_or(0) + n - 1) % n
                    } else {
                        (selected.unwrap_or(n - 1) + 1) % n
                    };
                    self.tree_menu.as_mut().unwrap().selected = Some(i);
                }
                "enter" => {
                    if let Some(i) = selected {
                        self.choose_tree_item(items[i], cx)
                    }
                }
                _ => self.tree_menu = None,
            }
            cx.notify();
            return true;
        }
        if let Some(dialog) = self.dialog.as_ref() {
            let options = dialog.choices();
            let n = options.len();
            match key {
                "tab" | "left" | "right" | "up" | "down" => {
                    let prev = matches!(key, "left" | "up") || (key == "tab" && shift);
                    self.dialog_index = (self.dialog_index + if prev { n - 1 } else { 1 }) % n;
                    cx.notify()
                }
                "escape" => self.answer("Cancel", w, cx),
                "enter" | "space" => {
                    if let Some(&choice) = options.get(self.dialog_index) {
                        self.answer(choice, w, cx)
                    }
                }
                _ => (),
            }
            return true;
        }
        false
    }
}
