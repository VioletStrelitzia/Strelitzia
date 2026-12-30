use super::*;
pub struct Batch<'a> {
    pub events: &'a mut Vec<Event>,
    pub turns: u32,
    pub records: u32,
}
/// Path selection runs against validated node boundaries. A field name is
/// matched as a complete JSON key, never by substring search in message text.
pub struct Record<'a> {
    pub entries: &'a [Entry],
    pub read: &'a dyn Fn(Range<usize>) -> Option<String>,
    pub lines: bool,
    pub offset: usize,
    pub fragment: Option<Cow<'a, str>>,
}
impl<'a> Record<'a> {
    pub fn map(
        &self,
        streamed: Option<usize>,
        schema: &Schema,
        timeline: &mut Batch<'_>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Issue> {
        if let Some(row) = streamed {
            return self.append(row, schema, timeline);
        }
        let Some(container) = schema.records.iter().find_map(|p| {
            self.select(0, p)
                .filter(|&i| p == "$" || self.entries[i].kind == Kind::List)
        }) else {
            return Err(Issue::Invalid(self.entries[0].range().start));
        };
        for row in self.list(container) {
            if cancelled() {
                return Err(Issue::Cancelled);
            }
            self.append(row, schema, timeline)?;
        }
        Ok(())
    }
    fn label(&self, span: Span) -> Option<String> {
        if span.b == 0 || span.range().len() > 128 {
            return None;
        }
        let s = (self.read)(span.range())?;
        if s.starts_with('"') {
            serde_json::from_str(&s).ok()
        } else {
            Some(s)
        }
    }
    fn local(&self, r: Range<usize>) -> Option<&str> {
        self.fragment
            .as_ref()?
            .get(r.start.checked_sub(self.offset)?..r.end.checked_sub(self.offset)?)
    }
    fn nodes(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.entries[index].next as usize;
        let mut i = index + 1;
        std::iter::from_fn(move || {
            if i >= end {
                return None;
            }
            let n = i;
            i = self.entries[i].next as usize;
            Some(n)
        })
    }
    fn list(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let array = self.entries[index].kind == Kind::List;
        (!array)
            .then_some(index)
            .into_iter()
            .chain(self.nodes(index).take(if array { usize::MAX } else { 0 }))
    }
    fn select(&self, mut node: usize, path: &str) -> Option<usize> {
        if path == "$" {
            return Some(node);
        }
        for key in path.split('.') {
            node = self.nodes(node).find(|&i| {
                let Some(r) = self.entries[i].key() else {
                    return false;
                };
                if let Some(raw) = self.local(r.clone()) {
                    return &raw[1..raw.len() - 1] == key
                        || (raw.len() <= 512
                            && raw.contains('\\')
                            && serde_json::from_str::<String>(raw).is_ok_and(|s| s == key));
                }
                if r.len() > 512 || r.len() < key.len() + 2 {
                    return false;
                }
                (self.read)(r).is_some_and(|v| {
                    &v[1..v.len() - 1] == key
                        || (v.contains('\\')
                            && serde_json::from_str::<String>(&v).is_ok_and(|s| s == key))
                })
            })?
        }
        Some(node)
    }
    fn first(&self, node: usize, paths: &[String]) -> Option<usize> {
        paths
            .iter()
            .filter_map(|p| self.select(node, p))
            .find(|&i| self.entries[i].kind != Kind::Null)
    }
    fn span(&self, index: Option<usize>) -> Span {
        let Some(i) = index else {
            return Span::default();
        };
        let r = self.entries[i].range();
        Span {
            a: r.start as u32,
            b: r.end as u32,
        }
    }
    fn role(&self, node: usize, fields: &[String], schema: &Schema) -> Option<Role> {
        fields.iter().find_map(|path| {
            let span = self.span(self.select(node, path));
            if let Some(raw) = self.local(span.range())
                && raw.len() >= 2
                && !raw.contains('\\')
            {
                return schema.classify(raw.trim_matches('"'));
            }
            schema.classify(&self.label(span)?)
        })
    }
    fn matches(&self, row: usize, path: &str, values: &[String]) -> bool {
        let Some(index) = self.select(row, path) else {
            return false;
        };
        let span = self.span(Some(index));
        if span.range().len() > 128 {
            return false;
        }
        if let Some(raw) = self.local(span.range())
            && !raw.contains('\\')
        {
            // The JSON parser already checked both quotes and all control
            // characters. Unescaped conditions require no further decoding.
            let label = raw
                .strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or(raw);
            return values.iter().any(|v| v == label);
        }
        self.label(span)
            .is_some_and(|s| values.iter().any(|v| v == &*s))
    }
    fn append(&self, row: usize, schema: &Schema, timeline: &mut Batch<'_>) -> Result<(), Issue> {
        let base = timeline.events.len();
        let role = self.role(row, &schema.role, schema).unwrap_or(Role::Event);
        let time = self.span(self.first(row, &schema.time));
        let parent_name = self.first(row, &schema.name);
        let parent_id = self.first(row, &schema.link);
        let start = self.entries[row].range().start as u32;
        timeline.records += 1;
        for part in &schema.parts {
            if let Some(when) = &part.when
                && !self.matches(row, when, &part.values)
            {
                continue;
            }
            let Some(block) = self.select(row, &part.path) else {
                continue;
            };
            let before = timeline.events.len();
            for item in self.list(block) {
                let tail_role = if part.tail_roles.is_empty() {
                    None
                } else {
                    let role = self.role(item, &part.role, schema);
                    if !role.is_some_and(|r| part.tail_roles.contains(&r)) {
                        timeline.events.truncate(before);
                        continue;
                    }
                    role
                };
                let Some(body) = self.first(item, &part.body) else {
                    continue;
                };
                let kind = self.entries[body].kind;
                if !matches!(kind, Kind::String | Kind::Map | Kind::List)
                    || (part.skip_empty
                        && kind == Kind::String
                        && self.entries[body].range().len() == 2)
                {
                    continue;
                }
                if timeline.events.len() >= MAX_EVENTS {
                    return Err(Issue::Limit);
                }
                let role = part
                    .kind
                    .or(tail_role)
                    .or_else(|| self.role(item, &part.role, schema))
                    .unwrap_or(role);
                timeline.events.push(Event {
                    role,
                    kind,
                    record: timeline.records,
                    turn: 0,
                    pair: None,
                    start,
                    time,
                    body: self.span(Some(body)),
                    name: self.span(self.first(item, &part.name).or(parent_name)),
                    link: self.span(self.first(item, &part.link).or(parent_id)),
                    single_line: self.lines,
                    fallback: false,
                });
            }
            if part.stop && timeline.events.len() > before {
                break;
            }
        }
        if timeline.events.len() == base {
            if base >= MAX_EVENTS {
                return Err(Issue::Limit);
            }
            timeline.events.push(Event {
                role,
                kind: self.entries[row].kind,
                record: timeline.records,
                turn: 0,
                pair: None,
                start,
                time,
                body: self.span(Some(row)),
                name: self.span(parent_name),
                link: self.span(parent_id),
                single_line: self.lines,
                fallback: true,
            });
        }
        // A custom schema can list parts in any order. Lookup and edit
        // anchors always follow original byte order, with one event per span.
        timeline.events[base..].sort_by_key(|e| e.body.a);
        let mut next = base;
        for i in base..timeline.events.len() {
            if next > base && timeline.events[i].body.a < timeline.events[next - 1].body.b {
                continue;
            }
            timeline.events.swap(i, next);
            next += 1;
        }
        timeline.events.truncate(next);
        if timeline.events[base..].iter().any(|e| e.role == Role::User) {
            timeline.turns += 1;
        }
        for e in &mut timeline.events[base..] {
            e.turn = timeline.turns;
        }
        Ok(())
    }
}
