// hygiene: allow-long(reason="Keep the platform input handler together so IME composition and UTF-16 conversions use the same selection.")
use super::*;
use commands::Kind;
mod dispatch;
mod writing;
use gpui::{
    ClipboardItem, EntityInputHandler, KeyDownEvent, MouseDownEvent, MouseMoveEvent, UTF16Selection,
};
use violet_core::{from_utf16, grapheme, to_utf16};

fn units(t: &Rope, r: Range<usize>) -> Range<usize> {
    to_utf16(t, r.start)..to_utf16(t, r.end)
}
fn bytes(t: &Rope, r: Range<usize>) -> Range<usize> {
    from_utf16(t, r.start)..from_utf16(t, r.end)
}
fn select(r: Range<usize>) -> Selection {
    Selection {
        anchor: r.start,
        head: r.end,
    }
}

impl Preedit {
    // XIM may repeat the marked text without changing the cursor. Never
    // drop an explicit UTF-16 selection or a changed replacement range.
    fn repeats(&self, value: &str) -> bool {
        self.marked.len() == value.len()
            && self.selection == Selection::at(self.marked.end)
            && self.rope.byte_slice(self.marked.clone()) == value
    }

    fn new(
        text: &Rope,
        replace: Range<usize>,
        value: &str,
        selection: Option<Range<usize>>,
    ) -> Self {
        let mut rope = text.clone();
        let start = text.byte_to_char(replace.start);
        if !replace.is_empty() {
            rope.remove(start..text.byte_to_char(replace.end));
        }
        rope.insert(start, value);
        let marked = replace.start..replace.start + value.len();
        let selection = if let Some(r) = selection {
            // The IME supplies UTF-16 offsets relative to its marked string.
            let base = to_utf16(text, replace.start);
            let byte = |offset| from_utf16(&rope, base.saturating_add(offset)).min(marked.end);
            Selection {
                anchor: byte(r.start),
                head: byte(r.end),
            }
        } else {
            Selection::at(marked.end)
        };
        Self {
            rope,
            replace,
            marked,
            selection,
            painted: false,
        }
    }
}

#[cfg(test)]
#[test]
fn preedit_uses_relative_utf16_without_modifying_the_selection() {
    let text = Rope::from_str("甲𠀀选中乙");
    let start = "甲𠀀".len();
    let range = start..start + "选中".len();
    let input = Preedit::new(&text, range.clone(), "𠀀pin", Some(2..4));
    assert_eq!(input.rope, "甲𠀀𠀀pin乙");
    assert_eq!(input.rope.byte_slice(input.selection.range()), "pi");
    assert_eq!(units(&input.rope, input.marked.clone()), 3..8);
    let next = Preedit::new(&text, range, "拼", Some(1..10));
    assert_eq!(next.selection, Selection::at(next.marked.end));
    assert!(!input.repeats("𠀀pin"));
    assert!(next.repeats("拼"));
    assert!(!next.repeats("品"));
    assert_eq!(text, "甲𠀀选中乙");
}

fn move_one(
    t: &Rope,
    sel: Selection,
    key: &str,
    shift: bool,
    ctrl: bool,
    view: Option<&Viewport>,
) -> Selection {
    let b = sel.head;
    let line = t.byte_to_line(b);
    let lr = line_range(t, line);
    let right = key == "right";
    let head = match key {
        "left" | "right" if !shift && sel.anchor != b => {
            if right {
                sel.range().end
            } else {
                sel.range().start
            }
        }
        "left" | "right" => {
            let mut to = grapheme(t, b, right);
            if ctrl {
                let next = |pos: usize| {
                    let pos = if right { pos } else { grapheme(t, pos, false) };
                    t.get_char(t.byte_to_char(pos))
                        .map(|c| c.is_alphanumeric() || c == '_')
                };
                let class = next(b);
                while next(to) == class {
                    let new = grapheme(t, to, right);
                    if new == to {
                        break;
                    }
                    to = new;
                }
            }
            to
        }
        "home" => {
            if ctrl {
                0
            } else {
                lr.start
            }
        }
        "end" => {
            if ctrl {
                t.len_bytes()
            } else {
                lr.end
            }
        }
        "up" | "down" | "pageup" | "pagedown" => {
            let down = matches!(key, "down" | "pagedown");
            let page = key.starts_with("page");
            let hit = view.and_then(|v| v.vertical(b, down, page));
            hit.filter(|i| *i != b).unwrap_or_else(|| {
                let dist = if page {
                    view.map_or(18, |v| {
                        (f32::from(v.bounds.size.height) / 26.).max(1.) as usize
                    })
                } else {
                    1
                };
                let target = if down {
                    (line + dist).min(t.len_lines() - 1)
                } else {
                    line.saturating_sub(dist)
                };
                let row = line_range(t, target);
                let col = t.byte_to_char(b) - t.byte_to_char(lr.start);
                t.char_to_byte((t.byte_to_char(row.start) + col).min(t.byte_to_char(row.end)))
            })
        }
        _ => b,
    };
    Selection {
        anchor: if shift { sel.anchor } else { head },
        head,
    }
}
pub(crate) fn word(t: &Rope, pos: usize) -> Selection {
    let is_word = |b: usize| {
        t.get_char(t.byte_to_char(b))
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    };
    let mut a = pos;
    let mut b = pos;
    while a > 0 {
        let prev = grapheme(t, a, false);
        if !is_word(prev) {
            break;
        }
        a = prev;
    }
    while b < t.len_bytes() && is_word(b) {
        b = grapheme(t, b, true)
    }
    select(a..b)
}
impl Violet {
    fn input_base(&self) -> Option<(&Rope, Selection)> {
        if self.settings.row.is_some() || self.remote.attempt.is_some() {
            return None;
        }
        if let Some(p) = &self.palette {
            return Some((p.fields[p.field].text(), p.sel[p.field]));
        }
        if self.data_mode() {
            return None;
        }
        self.panes
            .get(self.active)
            .map(|p| (self.docs[&p.path].buffer.text(), *p.sel.last().unwrap()))
    }
    fn redraw_preedit(&self, cx: &mut Context<Self>) {
        // Preedit is a transient Rope. Neither the tab's dirty state nor
        // the file tree, outline and saved cursor position have changed.
        if self.palette.is_none()
            && self.dialog.is_none()
            && self.settings.row.is_none()
            && let Some(chrome) = &self.chrome
        {
            chrome.scrolled(cx);
        } else {
            cx.notify();
        }
    }
    fn input_view(&self) -> Option<(&Rope, Selection)> {
        if let Some(m) = &self.ime {
            Some((&m.rope, m.selection))
        } else {
            self.input_base()
        }
    }
    fn select_input(&mut self, s: Selection) {
        if let Some(p) = &mut self.palette {
            p.select(s)
        } else if !self.panes.is_empty() {
            let p = self.pane_mut();
            p.sel = vec![s];
            p.view.follow = true;
            p.highlight = None;
        }
    }
    pub(crate) fn insert(&mut self, range: Option<Range<usize>>, s: &str, cx: &mut Context<Self>) {
        self.ime = None;
        if self.dialog.is_some() || self.settings.row.is_some() {
            return;
        }
        if let Some(p) = &mut self.palette {
            if let Some(r) = range {
                p.select(select(r))
            }
            p.edit(s);
            if p.kind.review()
                || (p.field == 0
                    && !matches!(p.kind, Kind::Value(_) | Kind::Comment | Kind::Connect))
            {
                self.update_query(cx);
            } else {
                cx.notify();
            }
            return;
        }
        if self.data_mode() || !self.writable() {
            return;
        }
        let p = &mut self.panes[self.active];
        let doc = self.docs.get_mut(&p.path).unwrap();
        if let Some(r) = range {
            p.sel = vec![select(r)]
        }
        let dirty = doc.unsaved();
        let changes = doc.buffer.replace(&mut p.sel, s);
        let typing = dirty && doc.unsaved();
        self.finish_edit(changes, typing, cx);
    }
    pub(crate) fn clipboard_action(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.palette.is_none() && self.data_mode() {
            if id == "copy" {
                self.data_key("c", true, false, cx)
            }
            return;
        }
        let Some((t, s)) = self.input_base() else {
            return;
        };
        match id {
            "select-all" => self.select_input(select(0..t.len_bytes())),
            "copy" | "cut" => {
                let data = if self.palette.is_some() {
                    t.byte_slice(s.range()).to_string()
                } else {
                    self.pane()
                        .sel
                        .iter()
                        .map(|s| t.byte_slice(s.range()).to_string())
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                if !data.is_empty() {
                    cx.write_to_clipboard(ClipboardItem::new_string(data));
                    if id == "cut" {
                        self.insert(None, "", cx)
                    }
                }
            }
            "paste" => {
                if let Some(s) = cx.read_from_clipboard().and_then(|i| i.text()) {
                    self.insert(None, &s, cx)
                }
            }
            _ => {}
        }
    }
    pub fn down(&mut self, i: usize, e: &MouseDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.dismiss();
        self.active = i;
        self.clear_pdf_selection();
        self.focus.focus(w, cx);
        if self.pane().view.bounds.contains(&e.position)
            && let Some(drag) = self.pane_mut().view.press_scrollbar(e.position)
        {
            self.drag = Some(Drag::Scrollbar(i, drag));
            cx.notify();
            return;
        }
        if self.data_mode() {
            self.drag = None;
            self.data_down(e, cx);
            return;
        }
        if self.current().reading.is_some() && self.select_illustration(i, e.position, true) {
            cx.notify();
            return;
        }
        let p = self.pane();
        let file = self.current();
        if (p.mode == Mode::Reading || e.modifiers.control)
            && let Some((line, bitmap)) = p.view.diagram_at(e.position)
            && let Some((_, violet_document::Media::Diagram(source))) =
                file.doc.diagram_start(line, &file.pending)
        {
            let source = source.clone();
            self.serial += 1;
            self.diagram_tiles.clear(w);
            self.enlarged = Some(Box::new(ui::Enlarged::new(self.serial, source, bitmap)));
            self.drag = None;
            cx.notify();
            return;
        }
        if file.reading.is_some()
            && !e.modifiers.shift
            && let Some(target) = p.view.link_at(e.position).map(str::to_owned)
        {
            self.follow_book_link(&target);
            cx.notify();
            return;
        }
        if file.reading.is_none()
            && (e.modifiers.control || p.mode == Mode::Reading)
            && let Some(target) = p.view.click_target(e.position)
            && (e.modifiers.control
                || target.split_once('#').is_some_and(|(name, h)| {
                    !ws::remote(&p.path)
                        && violet_reader::Passage::parse(h).is_some()
                        && (tex::is_pdf(Path::new(name))
                            || violet_document::book::supported(Path::new(name)))
                }))
        {
            if target.starts_with("https://") || target.starts_with("http://") {
                #[cfg(target_os = "linux")]
                if graphics::active() {
                    let out = self.jobs.out.clone();
                    cx.background_executor()
                        .spawn(async move {
                            if !graphics::open_url(&target).await {
                                let _ =
                                    out.send(Event::Message("Could not open link".into())).await;
                            }
                        })
                        .detach();
                    return;
                }
                cx.open_url(&target);
                return;
            }
            if !ws::remote(&p.path)
                && target.split_once('#').is_some_and(|(name, h)| {
                    (h.starts_with("page=") || h.starts_with("chapter="))
                        && (tex::is_pdf(Path::new(name))
                            || violet_document::book::supported(Path::new(name))
                            || name.ends_with(".pdb"))
                })
            {
                self.follow_citation(&target, cx);
                cx.notify();
                return;
            }
            let p = self.pane();
            let wiki = target.strip_prefix("\0wiki");
            if !ws::remote(&p.path)
                && (wiki.is_some()
                    || target.split_once('#').is_some_and(|(_, h)| {
                        !h.strip_prefix('L')
                            .is_some_and(|n| n.parse::<usize>().is_ok())
                    }))
            {
                self.navigate_notes(
                    navigation::Request::Link(
                        p.path.clone(),
                        wiki.unwrap_or(&target).to_owned(),
                        wiki.is_some(),
                        e.modifiers.alt,
                    ),
                    cx,
                );
                return;
            }
            if wiki.is_some() {
                self.message = "Local notes only".into();
                return;
            }
            let (file, line) = ws::split_line(&target);
            let file = file.replace("%20", " ");
            if ws::remote(&p.path) {
                if let Some(parent) = p.path.parent()
                    && let Ok(path) = ws::resolve(parent, Path::new(&file))
                {
                    self.open(path, Some(line), e.modifiers.alt, false);
                }
                cx.notify();
                return;
            }
            let base = p.path.parent().filter(|p| p.is_absolute()).or_else(|| {
                self.roots
                    .iter()
                    .find(|p| p.is_absolute() && !self.navigation.paused.blocks(p))
                    .map(PathBuf::as_path)
            });
            let path = base.unwrap_or(Path::new(".")).join(&file);
            let path = if self.navigation.paused.blocks(&path) || path.is_file() {
                path
            } else {
                self.roots
                    .iter()
                    .filter(|r| r.is_absolute() && !self.navigation.paused.blocks(r))
                    .map(|r| r.join(&file))
                    .find(|path| !self.navigation.paused.blocks(path) && path.is_file())
                    .unwrap_or(path)
            };
            self.open(path, Some(line), e.modifiers.alt, false);
            cx.notify();
            return;
        }
        if p.mode == Mode::Source
            && e.position.x < p.view.bounds.left() + px(54.)
            && let Some(n) = p.view.row_at(e.position)
        {
            self.fold(n);
            cx.notify();
            return;
        }
        let Some(pos) = p.view.hit(e.position) else {
            return;
        };
        let t = self.current().buffer.text();
        let pos = boundary(t, pos);
        if p.mode == Mode::Live
            && self.writable()
            && markdown(&p.path)
            && e.click_count == 1
            && !e.modifiers.shift
            && !e.modifiers.alt
            && self.current().doc.task_at(t, pos)
        {
            self.pane_mut().sel = vec![Selection::at(pos)];
            self.writing_command("task", cx);
            cx.notify();
            return;
        }
        let sel = match e.click_count {
            2 => word(t, pos),
            3.. => select(line_range(t, t.byte_to_line(pos))),
            _ if e.modifiers.shift => Selection {
                anchor: p.sel.last().unwrap().anchor,
                head: pos,
            },
            _ => Selection::at(pos),
        };
        let p = self.pane_mut();
        if e.modifiers.alt {
            p.sel.push(sel)
        } else {
            p.sel = vec![sel]
        }
        p.highlight = None;
        if e.click_count == 1 {
            self.drag = Some(Drag::Select(i))
        }
        w.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    pub fn end_drag(&mut self, cx: &mut Context<Self>) {
        let drag = self.drag.take();
        if let Some(d) = drag
            && self.reading().is_some_and(|r| !r.notes.entries.is_empty())
            && let Some(id) = self.clicked_note(d)
        {
            self.reveal_note(id);
            cx.notify();
        }
        if let Some(Drag::Select(i)) = drag
            && self.panes.get(i).is_some_and(|p| p.mode == Mode::Live)
        {
            cx.notify();
        }
    }
    pub fn mouse_move(&mut self, e: &MouseMoveEvent, _w: &mut Window, cx: &mut Context<Self>) {
        if !e.dragging() {
            self.end_drag(cx);
            return;
        }
        let Some(drag) = self.drag else { return };
        let x = f32::from(e.position.x);
        match drag {
            Drag::Field(ix) => {
                if let Some(p) = self.palette.as_mut().filter(|p| p.field == ix)
                    && let Some(b) = p.field_map.hit(ix, e.position.x)
                {
                    let cursor = boundary(p.fields[ix].text(), b);
                    if p.sel[ix].head == cursor {
                        return;
                    }
                    p.sel[ix].head = cursor;
                    _w.notify_text_input_changed(&self.focus);
                } else {
                    return;
                }
            }
            Drag::Pdf => {
                self.pdf_select(e.position, false);
            }
            Drag::Grid(i) if i == self.active && self.sheet().is_some() => {
                let Some((cell, _)) = self
                    .current()
                    .model()
                    .and_then(|m| self.pane().view.data_hit(m, e.position))
                else {
                    return;
                };
                self.extend_cells(cell, true);
            }
            Drag::Illustration(i) => {
                self.select_illustration(i, e.position, false);
            }
            Drag::Trace(i) => {
                let Some(r) = self.panes.get_mut(i).and_then(|p| p.reader.as_mut()) else {
                    return;
                };
                if let Some(b) = r.body.view.hit(e.position) {
                    r.selection.head = boundary(&r.text, b);
                }
            }
            Drag::Message => {
                let Some(p) = &mut self.palette else { return };
                if let Some(b) = p.message.as_ref().and_then(|m| m.view.hit(e.position)) {
                    p.sel[0].head = boundary(p.fields[0].text(), b);
                }
            }
            Drag::TraceScroll(i, scroll) => {
                if let Some(r) = self.panes.get_mut(i).and_then(|p| p.reader.as_mut()) {
                    r.body.view.drag_scrollbar(scroll, e.position)
                }
            }
            Drag::MessageScroll(scroll) => {
                if let Some(r) = self.palette.as_mut().and_then(|p| p.message.as_mut()) {
                    r.view.drag_scrollbar(scroll, e.position)
                }
            }
            Drag::Select(i) if i < self.panes.len() => {
                let pane = &mut self.panes[i];
                let Some(pos) = pane.view.hit(e.position) else {
                    return;
                };
                let head = boundary(self.docs[&pane.path].buffer.text(), pos);
                let selection = pane.sel.last_mut().unwrap();
                if selection.head == head {
                    return;
                }
                selection.head = head;
            }
            Drag::Sidebar => self.docks.resize(x),
            Drag::Divider => {
                let left = f32::from(self.panes[0].view.bounds.left());
                self.split = ((x - left) / self.docks.frame.center.max(1.)).clamp(0.25, 0.75);
            }
            Drag::Scrollbar(i, drag) if i < self.panes.len() => {
                self.panes[i].view.drag_scrollbar(drag, e.position);
            }
            _ => return,
        }
        cx.notify();
    }
    pub fn key(&mut self, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let key = k.key.as_str();
        let m = k.modifiers;
        // WM_SYSCOMMAND handles Alt+F4, including the unsaved-changes check.
        // The data grid otherwise consumes keys it does not recognize.
        #[cfg(windows)]
        if m.alt && !m.control && key == "f4" {
            return;
        }
        if self.remote.attempt.is_some() {
            if self.login_key(e, cx) {
                w.prevent_default();
                cx.stop_propagation()
            }
            return;
        }
        if self.popup_key(key, w, cx) || self.modal_key(key, m.shift, w, cx) {
            w.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.ime.is_some() && key != "escape" && !m.control {
            return;
        }
        let chord = dispatch::chord(e);
        let mut needs_notify = true;
        if self.settings.row.is_some() {
            self.settings_key(key, m.shift, &chord, w);
        } else if key == "tab"
            && !m.control
            && !m.alt
            && self.palette.as_ref().is_some_and(|p| p.kind.switchable())
        {
            self.cycle_category(m.shift, cx)
        } else if self.palette.as_ref().is_some_and(|p| p.kind.is_find())
            && matches!(chord.as_ref(), "alt-c" | "alt-w")
        {
            self.toggle_find_option(if key == "c" { "case" } else { "word" }, cx);
        } else if m.control
            && key == "enter"
            && self
                .palette
                .as_ref()
                .is_some_and(|p| matches!(p.kind, Kind::Events(..)))
        {
            self.filter_results(cx);
        } else if self.palette.is_none() && chord == "ctrl-c" && self.pdf_copy(cx) {
            // Clipboard belongs to the visible PDF selection.
        } else if self
            .palette
            .as_ref()
            .is_some_and(|p| p.kind == Kind::Connect)
            && matches!(key, "tab" | "up" | "down" | "enter")
        {
            if key == "enter" {
                self.submit_remote(cx)
            } else if m.alt {
                self.remote.cycle_method()
            } else {
                let p = self.palette.as_mut().unwrap();
                p.field = (p.field + if key == "up" || m.shift { 3 } else { 1 }) % 4;
            }
        } else if key == "escape"
            && self
                .palette
                .as_ref()
                .is_some_and(|p| p.kind == Kind::Connect)
        {
            self.dismiss();
        } else if self.palette.is_none()
            && !m.control
            && !m.shift
            && !m.alt
            && self.reading_key(key, w)
        {
            // Reading has page navigation even when no text caret is visible.
        } else if self.review_key(key, m.control, m.shift, m.alt, cx) {
            // Sidebar navigation leaves the result set alive.
        } else if let Some(id) = self.binding(&chord) {
            // Keep clipboard shortcuts in the focused field, including connection forms.
            if matches!(id, "select-all" | "copy" | "cut" | "paste") {
                self.clipboard_action(id, cx)
            } else {
                self.command(id, w, cx)
            }
        } else if key == "escape"
            && self
                .palette
                .as_ref()
                .is_some_and(|p| matches!(p.kind, Kind::Value(_) | Kind::Comment))
        {
            self.cancel_value(cx);
        } else if key == "escape" {
            let overlay = self.palette.is_some()
                || self.ime.is_some()
                || self.docks.frame.left_floating
                || self.docks.frame.right_floating;
            self.dismiss();
            self.docks.close_drawers();
            if !overlay
                && self.zen
                && self.panes.get(self.active).is_none_or(|p| {
                    p.sel.len() == 1 && p.highlight.is_none() && p.sel[0].range().is_empty()
                })
            {
                self.zen = false;
                w.toggle_fullscreen()
            }
            if !overlay && !self.panes.is_empty() {
                if self.match_number(self.active).is_some() {
                    self.clear_match();
                }
                let zen = self.zen;
                let p = self.pane_mut();
                p.sel.truncate(1);
                p.cell_anchor = None;
                if zen {
                    p.sel[0] = Selection::at(p.sel[0].head);
                }
                p.highlight = None;
            }
        } else if self.palette.as_ref().is_some_and(|p| p.message.is_some())
            && matches!(key, "enter" | "tab")
        {
            if key == "enter" && m.control {
                self.choose(false, w, cx);
            } else {
                self.insert(None, if key == "enter" { "\n" } else { "\t" }, cx);
            }
        } else if self.palette.as_ref().is_some_and(|p| p.message.is_none())
            && matches!(key, "enter" | "up" | "down" | "tab")
        {
            let p = self.palette.as_mut().unwrap();
            match key {
                "tab" if p.kind == Kind::Replace => p.field = 1 - p.field,
                "enter" if p.kind == Kind::Replace && (p.field == 1 || m.control) => {
                    self.replace_matches(m.control, cx)
                }
                "enter" => self.choose(m.alt, w, cx),
                _ => self.cycle_result(key != "up"),
            }
        } else if key == "enter" && self.comparison_jump(m.alt) {
            // Read-only comparison selects the corresponding source line.
        } else if self.palette.is_none() && self.data_mode() {
            if self.trace_move(key, m.shift) {
                if let Some(chrome) = &self.chrome {
                    chrome.editor_changed(self.docks.outline, cx);
                    needs_notify = false;
                }
            } else {
                self.data_key(key, m.control, m.shift, cx);
            }
        } else if !m.control
            && !m.alt
            && matches!(key, "tab" | "enter" | "backspace")
            && (self.writing_command(
                if key == "tab" && m.shift {
                    "outdent"
                } else {
                    key
                },
                cx,
            ) || self.code_key(key, m.shift, cx))
        {
            // The complete per-caret transaction has already been applied.
        } else if let Some((t, s)) = self.input_base() {
            match key {
                "left" | "right" | "up" | "down" | "home" | "end" | "pageup" | "pagedown" => {
                    if let Some(p) = &self.palette {
                        let view = p.message.as_ref().map(|m| &m.view);
                        let s = move_one(t, s, key, m.shift, m.control, view);
                        self.select_input(s)
                    } else {
                        let p = self.pane();
                        let sels = p
                            .sel
                            .iter()
                            .map(|s| move_one(t, *s, key, m.shift, m.control, Some(&p.view)))
                            .collect();
                        let p = self.pane_mut();
                        p.sel = sels;
                        p.view.follow = true;
                        p.highlight = None;
                        if matches!(key, "up" | "down" | "pageup" | "pagedown") {
                            self.page_scroll(self.active, matches!(key, "down" | "pagedown"));
                        }
                    }
                }
                "delete" | "backspace" => {
                    let expand = |sel: Selection| {
                        if sel.range().is_empty() {
                            Selection {
                                anchor: sel.anchor,
                                head: grapheme(t, sel.head, key == "delete"),
                            }
                        } else {
                            sel
                        }
                    };
                    if self.palette.is_some() {
                        let r = expand(s).range();
                        self.insert(Some(r), "", cx)
                    } else if self.writable() {
                        let sels = self.pane().sel.iter().copied().map(expand).collect();
                        self.pane_mut().sel = sels;
                        self.insert(None, "", cx);
                        // insert has already scheduled the affected views.
                        needs_notify = false;
                    }
                }
                "enter" => {
                    let line = t.byte_slice(line_range(t, t.byte_to_line(s.head)));
                    let indent = line
                        .chars()
                        .take_while(|c| *c == ' ' || *c == '\t')
                        .take(256)
                        .collect::<String>();
                    let extra = if s.head > 0 && matches!(t.byte(s.head - 1), b'{' | b':' | b'[') {
                        "    "
                    } else {
                        ""
                    };
                    self.insert(None, &format!("\n{indent}{extra}"), cx)
                }
                "tab" => self.insert(None, "    ", cx),
                "d" if m.control && self.palette.is_none() && self.ime.is_none() => {
                    let r = s.range();
                    if r.is_empty() {
                        let sel = word(t, s.head);
                        self.select_input(sel)
                    } else {
                        self.select_next_occurrence(cx);
                    }
                }
                _ => return,
            }
        } else {
            return;
        }
        w.prevent_default();
        cx.stop_propagation();
        w.notify_text_input_changed(&self.focus);
        if needs_notify {
            cx.notify();
        }
    }
}

impl EntityInputHandler for Violet {
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        if self.remote.attempt.is_some() {
            return self.remote.needs_secret();
        }
        self.tree_menu.is_none()
            && self.popup.is_none()
            && self.settings.row.is_none()
            && self.dialog.is_none()
            && (self.palette.is_some() || (!self.data_mode() && self.writable()))
    }
    fn text_for_range(
        &mut self,
        r: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let (t, _) = self.input_view()?;
        let b = bytes(t, r);
        *actual = Some(units(t, b.clone()));
        Some(t.byte_slice(b).to_string())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let (t, s) = self.input_view()?;
        Some(UTF16Selection {
            range: units(t, s.range()),
            reversed: s.head < s.anchor,
        })
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.input_view()?.0.len_utf16_cu())
    }
    fn set_selected_text_range(&mut self, r: Range<usize>, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((t, _)) = self.input_view() {
            let sel = select(bytes(t, r));
            if let Some(m) = &mut self.ime {
                m.selection = sel;
                m.painted = false;
            } else {
                self.select_input(sel)
            }
            cx.notify();
        }
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.ime.as_ref().map(|m| units(&m.rope, m.marked.clone()))
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = self.ime.take() {
            self.insert(
                Some(m.replace),
                &m.rope.byte_slice(m.marked).to_string(),
                cx,
            )
        }
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.remote.attempt.is_some() {
            self.remote.secret_input(s);
            cx.notify();
            return;
        }
        if self.palette.is_none() && self.dialog.is_none() && self.writable() && !s.is_empty() {
            self.pane_mut().probe("input");
        }
        // Wayland cancels composition by deleting the temporary marked span.
        // It never entered the buffer, so don't delete the original selection.
        if s.is_empty()
            && let Some(m) = &self.ime
            && r.as_ref() == Some(&units(&m.rope, m.marked.clone()))
        {
            self.ime = None;
            self.redraw_preedit(cx);
            return;
        }
        if self.ime.is_none() && r.is_none() && self.pair_typed(s, cx) {
            w.notify_text_input_changed(&self.focus);
            return;
        }
        let range = self
            .ime
            .take()
            .map(|m| m.replace)
            .or_else(|| r.and_then(|r| self.input_base().map(|(t, _)| bytes(t, r))));
        let started = Pane::probe_start();
        self.insert(range, s, cx);
        w.notify_text_input_changed(&self.focus);
        if let Some(started) = started {
            tracing::info!(handler_us = started.elapsed().as_micros(), "edit handled");
        }
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        s: &str,
        sel: Option<Range<usize>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.remote.attempt.is_some() {
            return;
        }
        if s.is_empty() {
            if self.ime.take().is_some() {
                self.redraw_preedit(cx);
            }
            return;
        }
        self.jobs.input_started();
        if r.is_none() && sel.is_none() && self.ime.as_ref().is_some_and(|m| m.repeats(s)) {
            return;
        }
        let old = self.ime.take();
        let Some((t, current)) = self.input_base() else {
            return;
        };
        let replace = old
            .map(|m| m.replace)
            .or_else(|| r.map(|r| bytes(t, r)))
            .unwrap_or(current.range());
        self.ime = Some(Preedit::new(t, replace, s, sel));
        if self.palette.is_none() {
            self.pane_mut().view.follow = true;
            self.pane_mut().probe("preedit");
        }
        self.redraw_preedit(cx);
        w.notify_text_input_changed(&self.focus);
    }
    fn bounds_for_range(
        &mut self,
        r: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if let Some(p) = &self.palette {
            if let Some(m) = &p.message {
                return m
                    .view
                    .bounds_at(from_utf16(self.input_view()?.0, r.start))
                    .or(m.view.caret)
                    .or(Some(bounds));
            }
            return Some(bounds);
        }
        let t = self.input_view()?.0;
        let v = &self.pane().view;
        // Linux may query candidate bounds before the new layout has been painted.
        if let Some(m) = &self.ime
            && !m.painted
        {
            return v.bounds_at(m.marked.start).or(v.caret);
        }
        v.bounds_at(from_utf16(t, r.start)).or(v.caret)
    }
    fn character_index_for_point(
        &mut self,
        p: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        if self.palette.is_some() {
            return None;
        }
        let t = self.input_view()?.0;
        self.pane().view.hit(p).map(|b| to_utf16(t, b))
    }
}
