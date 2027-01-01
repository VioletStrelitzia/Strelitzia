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
        let mut fields = Fields {
            record: self,
            index: None,
        };
        if let Some(row) = streamed {
            return fields.append(row, schema, timeline);
        }
        let Some(container) = schema.records.iter().find_map(|p| {
            fields
                .select(0, p)
                .filter(|&i| p == "$" || self.entries[i].kind == Kind::List)
        }) else {
            return Err(Issue::Invalid(self.entries[0].range().start));
        };
        for row in self.list(container) {
            if cancelled() {
                return Err(Issue::Cancelled);
            }
            fields.append(row, schema, timeline)?;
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
}

// Record selectors frequently probe the same wide object for absent or
// alternative field names. Use a stack directory only at that node. A
// bucket is a candidate, never proof of equality. Escaped keys and
// collisions keep the original first-duplicate semantics.
struct Keys {
    row: usize,
    slots: [u32; 64],
}
fn bucket(key: &[u8]) -> usize {
    match key {
        [] => 0,
        [first, ..] => {
            (usize::from(*first) * 23 ^ usize::from(key[key.len() - 1]) * 7 ^ key.len()) & 63
        }
    }
}

impl Keys {
    fn prepare(record: &Record<'_>, row: usize) -> Option<Self> {
        let root = &record.entries[row];
        if root.kind != Kind::Map
            || root.children < if record.fragment.is_some() { 8 } else { 3 }
            || root.children > 512
        {
            return None;
        }
        let mut slots = [0; 64];
        for index in record.nodes(row) {
            let key = record.entries[index].key()?;
            // Schema paths are validated to at most 128 UTF-8 bytes.
            if key.len() > 512 {
                return None;
            }
            let remote;
            let raw = match record.local(key.clone()) {
                Some(raw) => raw,
                None => {
                    remote = (record.read)(key)?;
                    &remote
                }
            };
            if raw.contains('\\') {
                return None;
            }
            let target = &mut slots[bucket(&raw.as_bytes()[1..raw.len() - 1])];
            *target = if *target == 0 { index as u32 } else { NONE };
        }
        Some(Self { row, slots })
    }
}

struct Fields<'r, 'a> {
    record: &'r Record<'a>,
    index: Option<Keys>,
}
impl<'a> std::ops::Deref for Fields<'_, 'a> {
    type Target = Record<'a>;
    fn deref(&self) -> &Self::Target {
        self.record
    }
}
impl Fields<'_, '_> {
    fn named(&self, i: usize, key: &str) -> bool {
        let Some(r) = self.entries[i].key() else {
            return false;
        };
        if r.len() < key.len() + 2 {
            return false;
        }
        let raw;
        let s = match self.local(r.clone()) {
            Some(s) => s,
            None if r.len() <= 512 => {
                let Some(t) = (self.read)(r) else {
                    return false;
                };
                raw = t;
                &raw
            }
            _ => return false,
        };
        if s.len() == key.len() + 2 {
            return &s.as_bytes()[1..s.len() - 1] == key.as_bytes();
        }
        s.len() <= 512
            && s.contains('\\')
            && serde_json::from_str::<String>(s).is_ok_and(|t| t == key)
    }
    fn select(&self, mut node: usize, path: &str) -> Option<usize> {
        if path == "$" {
            return Some(node);
        }
        for key in path.split('.') {
            if let Some(index) = &self.index
                && node == index.row
            {
                match index.slots[bucket(key.as_bytes())] {
                    0 => return None,
                    NONE => (),
                    i => {
                        if !self.named(i as usize, key) {
                            return None;
                        }
                        node = i as usize;
                        continue;
                    }
                }
            }
            node = self.nodes(node).find(|&i| self.named(i, key))?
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
    fn append(
        &mut self,
        row: usize,
        schema: &Schema,
        timeline: &mut Batch<'_>,
    ) -> Result<(), Issue> {
        self.index = Keys::prepare(self.record, row);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    fn with_keys(keys: &[&str], local: bool, check: impl FnOnce(&Record<'_>, &Cell<usize>)) {
        let mut raw = String::from("{");
        let mut entries = vec![Entry {
            key_start: NONE,
            key_end: 0,
            start: 0,
            end: 0,
            parent: NONE,
            next: 1 + keys.len() as u32,
            children: keys.len() as u32,
            depth: 0,
            kind: Kind::Map,
        }];
        for (i, k) in keys.iter().enumerate() {
            if i > 0 {
                raw.push(',');
            }
            let key_start = raw.len() as u32;
            raw.push('"');
            raw.push_str(k);
            raw.push('"');
            let key_end = raw.len() as u32;
            raw.push_str(":0");
            entries.push(Entry {
                key_start,
                key_end,
                start: key_end + 1,
                end: key_end + 2,
                parent: 0,
                next: 2 + i as u32,
                children: 0,
                depth: 1,
                kind: Kind::Number,
            });
        }
        raw.push('}');
        entries[0].end = raw.len() as u32;
        let reads = Cell::new(0usize);
        let read = |r: Range<usize>| {
            reads.set(reads.get() + 1);
            raw.get(r).map(str::to_string)
        };
        check(
            &Record {
                entries: &entries,
                read: &read,
                lines: true,
                offset: 0,
                fragment: local.then_some(Cow::Borrowed(&raw)),
            },
            &reads,
        );
    }
    #[test]
    fn bucket_is_only_a_hint_duplicate_escape_and_collision_semantics_survive() {
        let mut keys = vec!["", "abx", "acx", "acx", "甲", "乙", "time", "中间值"];
        for local in [false, true] {
            with_keys(&keys, local, |record, _| {
                assert_eq!(bucket(b"abx"), bucket(b"acx"));
                let fields = Fields {
                    record,
                    index: Keys::prepare(record, 0),
                };
                assert!(fields.index.is_some());
                assert_eq!(fields.select(0, "acx"), Some(3));
                assert_eq!(fields.select(0, "adx"), None);
                assert_eq!(fields.select(0, "中间值"), Some(8));
            });
        }
        keys.insert(0, r"t\u0069me");
        with_keys(&keys, true, |record, _| {
            let fields = Fields {
                record,
                index: Keys::prepare(record, 0),
            };
            assert!(fields.index.is_none());
            assert_eq!(fields.select(0, "time"), Some(1));
        });
    }

    #[test]
    fn missing_candidates_do_not_reread_each_field_over_the_module_boundary() {
        let keys = ["abc", "abd", "abe", "abf", "abg", "abh", "abi", "abj"];
        with_keys(&keys, false, |record, reads| {
            let fields = Fields {
                record,
                index: Keys::prepare(record, 0),
            };
            for _ in 0..16 {
                assert_eq!(fields.select(0, "role"), None);
            }
            assert_eq!(reads.get(), keys.len());
        });
    }
}
