//! Match a file to a declarative schema. Only user settings and built-in
//! schemas are consulted. Opening a trace never loads tools from the project.
use super::*;
#[cfg(test)]
mod tests;
use commands::Choice;
use gpui::ScrollStrategy;
use violet_document::data::{
    Cell, Format, Model,
    trajectory::{Event as Item, Role, Schema, Timeline},
};

const AUTO: &str = "auto";
const RAW: &str = "json";
const DISPLAY: usize = violet_document::data::trajectory::EDIT_LIMIT;

#[derive(Clone, Default, Deserialize)]
#[serde(try_from = "BTreeMap<String,Schema>")]
pub(super) struct Registry(Arc<BTreeMap<String, Arc<Schema>>>);

impl TryFrom<BTreeMap<String, Schema>> for Registry {
    type Error = &'static str;
    fn try_from(raw: BTreeMap<String, Schema>) -> Result<Self, Self::Error> {
        if raw.len() > 32 {
            return Err("Too many trajectory schemas");
        }
        let mut all = BTreeMap::new();
        for (id, schema) in raw {
            if id.is_empty()
                || matches!(id.as_str(), AUTO | RAW)
                || id.len() > 64
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            {
                return Err("Invalid trajectory schema name");
            }
            schema.validate()?;
            all.insert(id, Arc::new(schema));
        }
        Ok(Self(Arc::new(all)))
    }
}

static BUILTINS: LazyLock<Registry> = LazyLock::new(|| {
    toml::from_str(include_str!("../../../assets/trajectories.toml"))
        .expect("bundled trajectory schemas")
});

impl Registry {
    fn select(&self, id: &str, text: &Rope) -> Option<Arc<Schema>> {
        match id {
            AUTO => self.detect(text),
            RAW => None,
            _ => self.0.get(id).or_else(|| BUILTINS.0.get(id)).cloned(),
        }
    }

    fn detect(&self, t: &Rope) -> Option<Arc<Schema>> {
        let probe = Schema::probe(t);
        if self.0.is_empty()
            && !["\"role\"", "\"steps\"", "\"type\"", "\"from\""]
                .iter()
                .any(|key| probe.contains(key))
        {
            return None;
        }
        Schema::detect(&probe, self.0.values().map(|s| (s, s.as_ref())))
            .or_else(|| {
                Schema::detect(
                    &probe,
                    BUILTINS
                        .0
                        .iter()
                        .filter(|(k, _)| !self.0.contains_key(*k))
                        .map(|(_, s)| (s, s.as_ref())),
                )
            })
            .cloned()
    }
}

impl Config {
    /// Called in the file worker only on the first page of a large local
    /// file. The ordinary JSON and remote file limits remain in force.
    pub(super) fn trace_probe(&self) -> impl Fn(&Path, &Rope) -> bool + use<> {
        let select = self.trace_selector();
        move |path, text| select(path, text).is_some()
    }

    /// The storage probe and initial index must use the same user overrides.
    pub(super) fn trace_selector(&self) -> impl Fn(&Path, &Rope) -> Option<Arc<Schema>> + use<> {
        let formats = self.formats.clone();
        let registry = self.trajectories.clone();
        move |path, page| {
            let ext = extension(path);
            let mount = formats.get(&ext);
            let template = mount
                .map(|m| m.0)
                .or_else(|| violet_document::data::Template::builtin(&ext));
            if !template.is_some_and(|t| json(t.format)) {
                return None;
            }
            registry.select(mount.and_then(|m| m.1.as_deref()).unwrap_or(AUTO), page)
        }
    }

    fn schemas(&self) -> impl Iterator<Item = (&str, &Arc<Schema>)> {
        self.trajectories
            .0
            .iter()
            .map(|(s, v)| (s.as_str(), v))
            .chain(
                BUILTINS
                    .0
                    .iter()
                    .filter(|(k, _)| !self.trajectories.0.contains_key(*k))
                    .map(|(s, v)| (s.as_str(), v)),
            )
    }
    pub(super) fn detect_trajectory(
        &self,
        analysis: &mut Analysis,
        path: &Path,
        t: &Rope,
    ) -> Option<Arc<Schema>> {
        let Analysis::Data(template) = analysis else {
            return None;
        };
        if !json(template.format) || t.len_bytes() > ws::TRACE_LIMIT as usize || t.len_bytes() == 0
        {
            return None;
        }
        let mount = self.formats.get(&extension(path));
        let requested = mount.and_then(|m| m.1.as_deref()).unwrap_or(AUTO);
        let schema = self.trajectories.select(requested, t)?;
        if !mount.is_some_and(|m| m.2) {
            template.open_as_data = true;
        }
        Some(schema)
    }

    pub(super) fn schema_choices(&self, query: &str) -> Vec<Choice> {
        let q = query.to_lowercase();
        let tr = |s: &'static str| {
            if self.language == language::Language::Chinese {
                language::chinese(s)
            } else {
                s
            }
        };
        [
            (AUTO, tr("Detect automatically")),
            (RAW, tr("Ordinary JSON tree")),
        ]
        .into_iter()
        .chain(self.schemas().map(|(id, s)| (id, s.title.as_str())))
        .filter(|(id, name)| id.to_lowercase().contains(&q) || name.to_lowercase().contains(&q))
        .map(|(id, title)| Choice::Schema(id.to_owned(), title.to_owned()))
        .collect()
    }
}

pub(super) fn json(format: Format) -> bool {
    matches!(
        format,
        Format::Json | Format::JsonLines | Format::JsonComments
    )
}

impl FileDoc {
    pub(super) fn supports_traces(&self) -> bool {
        self.pages.is_none()
            && self.buffer.text().len_bytes() <= ws::TRACE_LIMIT as usize
            && matches!(self.analysis,Analysis::Data(t) if json(t.format))
    }
    pub(super) fn timeline(&self) -> Option<&Timeline> {
        if let Model::Timeline(t) = self.model()? {
            Some(t)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Filter {
    #[default]
    All,
    Chat,
    Tools,
    Turns,
    Other,
}

impl Filter {
    fn matches(self, role: Role) -> bool {
        match self {
            Self::All => true,
            Self::Chat => matches!(role, Role::User | Role::Assistant | Role::System),
            Self::Turns => role == Role::User,
            Self::Tools => matches!(role, Role::Call | Role::Result | Role::Error),
            Self::Other => matches!(role, Role::Reasoning | Role::Event),
        }
    }
}

#[derive(Default)]
pub(super) struct Body {
    pub view: Viewport,
    pub plain: Document,
    pub pending: violet_document::Pending,
}

impl Body {
    pub fn wrapped() -> Self {
        let mut body = Self::default();
        body.view.wrap = true;
        body.view.width = Width::Full;
        body
    }
}

#[derive(Default)]
pub(super) struct Reader {
    pub narrow: bool,
    stamp: (u64, u64, u64),
    previews: Vec<Option<Preview>>,
    pub filter: Filter,
    filtered: Vec<u32>,
    pub list: UniformListScrollHandle,
    pub index: usize,
    pub text: Rope,
    pub truncated: bool,
    pub body: Body,
    pub selection: Selection,
}

struct Preview {
    index: usize,
    name: gpui::SharedString,
    text: gpui::SharedString,
}

impl Reader {
    /// GPUI asks for the same visible labels on every selection and scroll.
    /// Cache a fixed window by original event index, never by filtered row.
    pub fn labels(
        &mut self,
        index: usize,
        event: &Item,
        source: &Rope,
    ) -> (gpui::SharedString, gpui::SharedString) {
        const SLOTS: usize = 48;
        self.previews.resize_with(SLOTS, || None);
        let slot = &mut self.previews[index % SLOTS];
        if slot.as_ref().is_none_or(|v| v.index != index) {
            *slot = Some(Preview {
                index,
                name: event.name(source).unwrap_or_default().into(),
                text: event.preview(source, 92).into(),
            });
        }
        let p = slot.as_ref().unwrap();
        (p.name.clone(), p.text.clone())
    }

    pub fn len(&self, t: &Timeline) -> usize {
        if self.filter == Filter::All {
            t.events.len()
        } else {
            self.filtered.len()
        }
    }
    pub fn event_at(&self, row: usize) -> Option<usize> {
        if self.filter == Filter::All {
            Some(row)
        } else {
            self.filtered.get(row).map(|n| *n as usize)
        }
    }
    pub fn position(&self) -> usize {
        if self.filter == Filter::All {
            self.index
        } else {
            self.filtered
                .partition_point(|&i| (i as usize) < self.index)
        }
    }
    fn set_filter(&mut self, filter: Filter, t: &Timeline) {
        self.filter = filter;
        self.list = Default::default();
        let mut last_turn = None;
        self.filtered = if filter == Filter::All {
            vec![]
        } else {
            t.events
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    if !filter.matches(e.role) {
                        return false;
                    }
                    filter != Filter::Turns || last_turn.replace(e.turn) != Some(e.turn)
                })
                .map(|(i, _)| i as u32)
                .collect()
        };
        if self.filtered.is_empty() {
            self.filter = Filter::All
        }
    }
    fn includes(&self, index: usize) -> bool {
        self.filter == Filter::All || self.filtered.binary_search(&(index as u32)).is_ok()
    }
    fn show(&mut self, item: &Item, source: &Rope) {
        self.truncated = item.range().len() > DISPLAY;
        let label = if self.truncated {
            item.detail_preview(source)
        } else {
            item.value(source)
                .unwrap_or_else(|| source.byte_slice(item.range()).to_string())
        };
        self.text = Rope::from_str(&label);
        self.body = Body::wrapped();
        if matches!(
            item.role,
            Role::User | Role::Assistant | Role::System | Role::Reasoning
        ) && label.len() <= 32 << 10
            && label.contains(['#', '*', '`', '[', '>', '_', '-'])
        {
            self.body.plain = Document::markdown(&self.text, || false);
        }
        self.selection = Selection::default();
        self.list
            .scroll_to_item(self.position(), ScrollStrategy::Nearest);
    }
}

impl Violet {
    /// Search decoded text and tool IDs with the existing cancellable worker
    /// queue. Hits are event numbers, never external locations to open.
    pub(super) fn search_events(&mut self, query: String, id: u64) {
        if self.panes.is_empty() || self.current().timeline().is_none() {
            self.add_hits(id, vec![], true);
            return;
        }
        let doc = self.current().doc.clone();
        self.search = Cancel::default();
        let stop = self.search.clone();
        if !self.jobs.submit(false, move |sender| {
            let Some(s) = doc.snapshot() else { return };
            let Model::Timeline(trace) = &s.model else {
                return;
            };
            let number = query
                .strip_prefix('#')
                .and_then(|n| n.parse::<usize>().ok());
            let query = query.to_lowercase();
            let mut found = vec![];
            let range = match number {
                Some(k) if k > 0 && k <= trace.events.len() => k - 1..k,
                Some(_) => 0..0,
                None => 0..trace.events.len(),
            };
            for n in range {
                if stop.stopped() {
                    return;
                }
                let e = &trace.events[n];
                let name = e.name(&s.source).unwrap_or_default();
                let preview = e.preview(&s.source, 112);
                if number.is_none()
                    && !query.is_empty()
                    && !name.to_lowercase().contains(&query)
                    && !preview.to_lowercase().contains(&query)
                    && !e
                        .id(&s.source)
                        .is_some_and(|v| v.to_lowercase().contains(&query))
                    && (e.range().len() > DISPLAY
                        || !e
                            .value(&s.source)
                            .is_some_and(|v| v.to_lowercase().contains(&query)))
                {
                    continue;
                }
                let label = if name.is_empty() {
                    preview
                } else {
                    format!("{name}  ·  {preview}")
                };
                found.push(Hit {
                    path: PathBuf::new(),
                    line: n + 1,
                    label,
                    score: 0,
                });
                if found.len() == 512 || number.is_some() {
                    break;
                }
            }
            if !stop.stopped() {
                let _ = sender.send_blocking(Event::Hits(id, found, true));
            }
        }) {
            self.add_hits(id, vec![], true)
        }
    }

    pub(super) fn set_schema(&mut self, id: &str, cx: &mut Context<Self>) {
        self.dismiss();
        if self.panes.is_empty() || !self.current().supports_traces() {
            return;
        }
        let schema = self
            .config
            .trajectories
            .select(id, self.current().buffer.text());
        let path = self.pane().path.clone();
        let file = self.docs.get_mut(&path).unwrap();
        file.schema = schema;
        // Drop the old projection: its row indices belong to another schema.
        file.doc = Default::default();
        file.pending = Default::default();
        file.parse = ParseState::Deferred;
        file.parse_due = None;
        file.cache_weight = 0;
        for (i, p) in self
            .panes
            .iter_mut()
            .enumerate()
            .filter(|(_, p)| p.path == path)
        {
            p.reader = None;
            p.view.invalidate();
            if i == self.active && p.mode != Mode::Reading {
                p.mode = Mode::Live
            }
        }
        self.start_parse(&path);
        cx.notify()
    }

    pub(super) fn prepare_readers(&mut self, width: f32) {
        let split = self.panes.len() > 1;
        let mut follow = None;
        for (i, p) in self.panes.iter_mut().enumerate() {
            let file = &self.docs[&p.path];
            if p.mode == Mode::Source || file.schema.is_none() {
                p.reader = None;
                continue;
            }
            let Some(t) = file.timeline() else { continue };
            let stamp = (file.generation, file.buffer.revision(), file.parsed);
            let index = t.locate(p.sel.last().unwrap().range().start);
            let reader = p.reader.get_or_insert_with(Default::default);
            let narrow = width
                * (if split {
                    if i == 0 { self.split } else { 1. - self.split }
                } else {
                    1.
                })
                < 720.;
            if reader.narrow != narrow {
                reader.narrow = narrow;
                reader
                    .list
                    .scroll_to_item(reader.position(), ScrollStrategy::Center);
            }
            if reader.stamp != stamp || reader.index != index {
                let item = &t.events[index];
                if reader.stamp != stamp {
                    reader.previews.clear();
                    reader.set_filter(reader.filter, t)
                }
                if !reader.includes(index) {
                    reader.set_filter(Filter::All, t)
                }
                reader.stamp = stamp;
                reader.index = index;
                reader.show(item, file.buffer.text());
                if split && i == self.active {
                    follow = Some(item.range().start)
                }
            }
        }
        if let Some(start) = follow {
            let i = 1 - self.active;
            if self.panes[i].path == self.panes[self.active].path
                && self.panes[i].mode == Mode::Source
            {
                let text = self.docs[&self.panes[i].path].buffer.text();
                self.panes[i].view.jump(text.byte_to_line(start));
            }
        }
    }

    pub(super) fn trace_filter(&mut self, filter: Filter) {
        let p = &mut self.panes[self.active];
        let Some(t) = self.docs[&p.path].timeline() else {
            return;
        };
        let Some(reader) = &mut p.reader else { return };
        reader.set_filter(filter, t);
        if !reader.includes(reader.index) {
            let at = if reader.filter == Filter::Turns {
                reader.position().saturating_sub(1)
            } else {
                0
            };
            let n = reader.event_at(at).unwrap();
            p.sel = vec![Selection::at(t.events[n].range().start)];
        } else {
            reader
                .list
                .scroll_to_item(reader.position(), ScrollStrategy::Nearest)
        }
    }

    pub(super) fn trace_row(&mut self, index: usize) {
        self.select_cell(Cell { row: index, col: 0 });
    }

    pub(super) fn trace_move(&mut self, key: &str, shift: bool) -> bool {
        let Some(t) = self.current().timeline() else {
            return false;
        };
        let Some(r) = self.pane().reader.as_deref() else {
            return false;
        };
        let row = r.position();
        let n = r.len(t);
        let next = match key {
            "tab" if shift => row.saturating_sub(1),
            "tab" | "down" => (row + 1).min(n.saturating_sub(1)),
            "up" => row.saturating_sub(1),
            "home" => 0,
            "end" => n.saturating_sub(1),
            "pageup" | "pagedown" => {
                let d = if key == "pageup" { 1. } else { -1. };
                let v = &mut self.pane_mut().reader.as_mut().unwrap().body.view;
                v.scroll(Point::new(px(0.), v.bounds.size.height * (d * 0.86)));
                return true;
            }
            "left" | "right" | "space" => {
                if let Some(ix) = t.events[r.index].pair {
                    self.trace_row(ix as usize)
                }
                return true;
            }
            _ => return false,
        };
        if let Some(ix) = r.event_at(next) {
            self.trace_row(ix)
        }
        true
    }
}
