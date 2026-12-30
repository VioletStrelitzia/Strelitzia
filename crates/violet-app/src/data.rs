//! Bind built-in data templates to paths and route actions to the normal buffer.
//! The palette only holds an uncommitted literal, never a second document.
use super::*;
use commands::Kind;
use gpui::{ClipboardItem, MouseDownEvent};
use violet_document::data::{Cell, Format, Model, Template, valid_separator};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    template: String,
    schema: Option<String>,
    delimiter: Option<char>,
    header: Option<bool>,
    view: Option<Initial>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Initial {
    Source,
    Data,
}

#[derive(Clone, Deserialize)]
#[serde(try_from = "Options")]
pub(super) struct Mount(
    pub(super) Template,
    pub(super) Option<String>,
    pub(super) bool,
);

impl TryFrom<Options> for Mount {
    type Error = &'static str;
    fn try_from(opts: Options) -> Result<Self, Self::Error> {
        let mut t = Template::builtin(&opts.template).ok_or("Unknown data template")?;
        if !t.is_table() && (opts.header.is_some() || opts.delimiter.is_some()) {
            return Err("Only delimited tables have a header and delimiter");
        }
        if let Some(c) = opts.delimiter {
            if !c.is_ascii() || !valid_separator(c as u8) {
                return Err(
                    "Expected one printable ASCII separator or tab, excluding double quote",
                );
            }
            t.format = Format::Delimited(c as u8);
        }
        t.header = opts.header.unwrap_or(t.header);
        let explicit = opts.view.is_some();
        if opts.schema.is_some()
            && !matches!(
                t.format,
                Format::Json | Format::JsonLines | Format::JsonComments
            )
        {
            return Err("Trajectory schemas require a JSON template");
        }
        if let Some(view) = opts.view {
            t.open_as_data = matches!(view, Initial::Data);
        }
        Ok(Self(t, opts.schema, explicit))
    }
}

impl Config {
    pub(super) fn template(&self, extension: &str) -> Option<Template> {
        self.formats
            .get(extension)
            .map(|mount| mount.0)
            .or_else(|| Template::builtin(extension))
    }
}

impl FileDoc {
    pub(super) fn template(&self) -> Option<Template> {
        match self.analysis {
            Analysis::Data(template) if self.can_parse() => Some(template),
            _ => None,
        }
    }
    pub(super) fn model(&self) -> Option<&Model> {
        if !matches!(self.parse, ParseState::Ready) {
            return None;
        }
        let s = self.doc.snapshot()?;
        s.source.is_instance(self.buffer.text()).then_some(&s.model)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Edit {
    generation: u64,
    revision: u64,
    cell: Cell,
}

impl Edit {
    fn current(self, doc: &FileDoc) -> bool {
        self.generation == doc.generation && self.revision == doc.buffer.revision()
    }
}

impl Violet {
    /// At launch a single explicit local data file is certain to be visible.
    /// Build its index alongside window creation, in the file worker. Lazy
    /// sessions, batches, line targets and previews use ordinary scheduling.
    pub(super) fn open_initial_data(&mut self, path: &Path) -> bool {
        if !path.is_absolute() || ws::remote(path) || line_target(path).is_some() {
            return false;
        }
        let Some(template) = self
            .config
            .template(&extension(path))
            .filter(|t| t.open_as_data)
        else {
            return false;
        };
        let Ok(resolved) = ws::canonicalize(path) else {
            return false;
        };
        if !matches!(Analysis::for_path(&resolved,&self.config),Analysis::Data(t) if t==template) {
            return false;
        }
        self.open_id += 1;
        self.load_file(resolved, None, false, false, Some(template), self.open_id);
        true
    }

    /// The active source cursor guides the passive data pane. Leave the
    /// source pane's own editable selection intact in the reverse direction.
    pub(super) fn follow_data_cursor(&mut self) {
        if self.panes.len() != 2 {
            return;
        }
        let source = &self.panes[self.active];
        let other = 1 - self.active;
        let data = &self.panes[other];
        if source.mode != Mode::Source || data.mode == Mode::Source || data.path != source.path {
            return;
        }
        let Some(model) = self.docs[&source.path].model() else {
            return;
        };
        let cell = model.locate(source.sel.last().unwrap().range().start);
        if let Some(r) = model.range(cell)
            && data.sel.last().unwrap().range().start != r.start
        {
            let pane = &mut self.panes[other];
            pane.sel = vec![Selection::at(r.start)];
            pane.view.follow = true;
        }
    }

    pub(super) fn peer_highlight(&self, i: usize) -> Option<Range<usize>> {
        let pane = self.panes.get(i)?;
        if i == self.active
            || pane.mode != Mode::Source
            || pane.path != self.pane().path
            || !self.data_mode()
        {
            return None;
        }
        let model = self.current().model()?;
        let cell = model.locate(self.pane().sel.last()?.range().start);
        if let Model::Outline(tree) = model
            && tree.entries[cell.row].kind.group()
        {
            return tree.entries[cell.row].key();
        }
        model.range(cell)
    }

    pub(super) fn data_mode(&self) -> bool {
        self.panes
            .get(self.active)
            .is_some_and(|p| p.mode != Mode::Source && self.docs[&p.path].template().is_some())
    }

    pub(super) fn set_data_mode(&mut self, id: &str) {
        let pane = self.pane_mut();
        pane.mode = match (id, pane.mode) {
            ("source", _) | ("edit", Mode::Live | Mode::Reading) => Mode::Source,
            ("read", Mode::Reading) => Mode::Live,
            ("read", _) => Mode::Reading,
            _ => Mode::Live,
        };
        let mode = pane.mode;
        let cursor = pane.sel.last().unwrap().range().start;
        let n = self.current().buffer.text().byte_to_line(cursor);
        let pane = self.pane_mut();
        pane.view.invalidate();
        pane.view.jump(n);
        if mode == Mode::Source {
            pane.view.anchor = cursor;
        }
    }

    fn source_at(&mut self, range: Range<usize>) {
        let path = self.pane().path.clone();
        if let Some(ix) = self
            .panes
            .iter()
            .position(|p| p.path == path && p.mode == Mode::Source)
        {
            self.active = ix;
        }
        let pane = self.pane_mut();
        pane.sel = vec![Selection {
            anchor: range.start,
            head: range.end,
        }];
        self.set_data_mode("source");
    }

    pub(super) fn select_cell(&mut self, cell: Cell) -> bool {
        let Some(range) = self.current().model().and_then(|m| m.range(cell)) else {
            return false;
        };
        let pane = self.pane_mut();
        pane.sel = vec![Selection::at(range.start)];
        pane.highlight = None;
        pane.view.follow = true;
        true
    }

    pub(super) fn data_down(&mut self, e: &MouseDownEvent, cx: &mut Context<Self>) {
        let Some(model) = self.current().model() else {
            return;
        };
        let Some((cell, toggle)) = self.pane().view.data_hit(model, e.position) else {
            return;
        };
        if e.modifiers.control {
            if let Some(range) = model.range(cell) {
                self.source_at(range);
            }
        } else if self.select_cell(cell) {
            if toggle && e.click_count == 1 {
                self.toggle_group(cell);
            } else if !toggle && e.click_count == 2 {
                self.edit_cell(cell, cx);
            }
        }
        cx.notify();
    }

    fn toggle_group(&mut self, cell: Cell) {
        let pane = &mut self.panes[self.active];
        if let Some(model) = self.docs[&pane.path].model() {
            pane.view.toggle_data(model, cell.row);
        }
    }

    fn edit_cell(&mut self, cell: Cell, cx: &mut Context<Self>) {
        let d = self.current();
        let Some(model) = d.model() else {
            return;
        };
        if let Model::Outline(tree) = model
            && tree.entries[cell.row].children != 0
        {
            self.toggle_group(cell);
            return;
        }
        if !self.writable() {
            self.message = "Read only".into();
            return;
        }
        let Some(value) = model.field(d.buffer.text(), cell) else {
            if let Some(range) = model.range(cell) {
                self.source_at(range);
                self.message = "Edit this value in source".into();
            }
            return;
        };
        let edit = Edit {
            generation: d.generation,
            revision: d.buffer.revision(),
            cell,
        };
        let multiline = matches!(model, Model::Timeline(_));
        self.palette(Kind::Value(edit), cx);
        let p = self.palette.as_mut().unwrap();
        if multiline {
            p.message = Some(Box::new(trajectory::Body::wrapped()));
        }
        p.fields[0] = Buffer::new(Rope::from_str(&value));
        p.sel[0] = Selection {
            anchor: 0,
            head: value.len(),
        };
    }

    pub(super) fn commit_cell(&mut self, edit: Edit, cx: &mut Context<Self>) -> bool {
        let fail = |v: &mut Self, message: &str| {
            if let Some(p) = &mut v.palette {
                p.note = message.into();
            }
            false
        };
        if !self.data_mode() || !edit.current(self.current()) || !self.writable() {
            return fail(self, "Document changed");
        }
        let d = self.current();
        let Some(model) = d.model() else {
            return fail(self, "Document changed");
        };
        let value = self.palette.as_ref().unwrap().query();
        let Some(replacement) = model.replacement(d.buffer.text(), edit.cell, &value) else {
            return fail(self, "Invalid value");
        };
        let range = model.range(edit.cell).unwrap();
        let old = d.buffer.text().byte_slice(range.clone());
        if old == replacement.as_str() {
            self.dismiss();
            return true;
        }
        self.dismiss();
        let pane = &mut self.panes[self.active];
        let start = range.start;
        pane.sel = vec![Selection {
            anchor: start,
            head: range.end,
        }];
        let changes = self
            .docs
            .get_mut(&pane.path)
            .unwrap()
            .buffer
            .replace(&mut pane.sel, &replacement);
        pane.sel[0] = Selection::at(start);
        self.after_edit(changes, cx);
        true
    }

    pub(super) fn data_key(&mut self, key: &str, ctrl: bool, shift: bool, cx: &mut Context<Self>) {
        let pane = &mut self.panes[self.active];
        let doc = &self.docs[&pane.path];
        let Some(model) = doc.model() else {
            return;
        };
        let cell = model.locate(pane.sel.last().unwrap().range().start);
        match key {
            "left" | "right" | "up" | "down" | "pageup" | "pagedown" | "home" | "end" | "tab" => {
                let key = if key == "tab" && matches!(model, Model::Outline(_)) {
                    if shift { "up" } else { "down" }
                } else {
                    key
                };
                let next = pane.view.data_move(model, cell, key, ctrl, shift);
                self.select_cell(next);
            }
            "c" if ctrl => {
                let part = pane.reader.as_ref().and_then(|r| {
                    let range = r.selection.range();
                    (!range.is_empty()).then(|| r.text.byte_slice(range).to_string())
                });
                if let Some(value) = part.or_else(|| model.value(doc.buffer.text(), cell)) {
                    cx.write_to_clipboard(ClipboardItem::new_string(value));
                }
            }
            "enter" if ctrl => {
                if let Some(range) = model.range(cell) {
                    self.source_at(range);
                }
            }
            "enter" | "f2" => self.edit_cell(cell, cx),
            "space" => self.toggle_group(cell),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mount_templates_and_reject_incompatible_settings() {
        let config: Config = toml::from_str(
            r#"
            [formats]
            psv = {template="csv", delimiter="|", header=false}
            json = {template="json", view="data"}
            conf = {template="toml", view="source"}
        "#,
        )
        .unwrap();
        for (name, kind, open) in [
            ("events.PSV", Format::Delimited(b'|'), true),
            ("data.JSON", Format::Json, true),
            ("server.conf", Format::Toml, false),
            ("0.yml", Format::Yaml, false),
            ("a.TSV", Format::Delimited(b'\t'), true),
        ] {
            let Analysis::Data(template) = Analysis::for_path(Path::new(name), &config) else {
                panic!()
            };
            assert_eq!((template.format, template.open_as_data), (kind, open));
        }
        assert!(!config.template("psv").unwrap().header);
        for raw in [
            "template='invalid'",
            "template='toml'\nheader=true",
            "template='csv'\ndelimiter='分'",
        ] {
            assert!(toml::from_str::<Config>(&format!("[formats.x]\n{raw}")).is_err());
        }
    }
}
