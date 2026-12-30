//! Store one index per matched event. Labels and byte locations are derived
//! from the versioned projection for visible rows only.
use super::*;
use commands::Kind;
use violet_core::find::{Options, Query};
use ws::review::Version;

fn search(
    timeline: &Timeline,
    text: &Rope,
    query: &str,
    stop: &Cancel,
) -> Result<Vec<u32>, &'static str> {
    if query.len() > 4096 {
        return Err("Query exceeds 4096 bytes");
    }
    if let Some(k) = query
        .strip_prefix('#')
        .and_then(|n| n.parse::<usize>().ok())
    {
        return Ok(if k > 0 && k <= timeline.events.len() {
            vec![(k - 1) as u32]
        } else {
            vec![]
        });
    }
    let condition = insights::Condition::parse(query);
    let query = condition.text.as_str();
    let mut large = None;
    let mut found = Vec::new();
    for (n, e) in timeline.events.iter().enumerate() {
        if stop.stopped() {
            return Err("Cancelled");
        }
        let name = if condition.needs_name() {
            e.name(text).unwrap_or_default()
        } else {
            String::new()
        };
        if !condition.matches(e, &name) {
            continue;
        }
        if !query.is_empty()
            && !name.to_lowercase().contains(query)
            && !e.id(text).is_some_and(|v| v.to_lowercase().contains(query))
        {
            let matched = if e.range().len() <= DISPLAY {
                e.value(text)
                    .is_some_and(|v| v.to_lowercase().contains(query))
            } else {
                // Preserve decoded previews. For large data fields scan the
                // original bytes in 64 KiB windows, never decode a whole blob.
                if large.is_none() {
                    large = Some(Query::new(
                        query,
                        Options {
                            ignore_case: true,
                            whole_word: false,
                        },
                    )?);
                }
                e.preview(text, 112).to_lowercase().contains(query)
                    || large
                        .as_mut()
                        .unwrap()
                        .contains_in(text, e.range(), || stop.stopped())
            };
            if !matched {
                continue;
            }
        }
        found.push(n as u32);
    }
    Ok(found)
}
impl Violet {
    pub(crate) fn search_events(&mut self, query: String, id: u64) {
        if self.panes.is_empty() || self.current().timeline().is_none() {
            self.receive_events(id, Err("Document changed"));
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
            let result = search(trace, &s.source, &query, &stop);
            if !stop.stopped() {
                let _ = sender.send_blocking(Event::TraceMatches(id, result));
            }
        }) {
            self.receive_events(id, Err("Search queue busy"))
        }
    }
    pub(crate) fn receive_events(&mut self, id: u64, result: Result<Vec<u32>, &'static str>) {
        if id != self.search_id {
            return;
        }
        let current = self
            .panes
            .get(self.active)
            .and_then(|p| self.docs.get(&p.path))
            .map(FileDoc::version);
        let Some(p) = &mut self.palette else { return };
        let Kind::Events(version) = p.kind else {
            return;
        };
        p.busy = false;
        if current != Some(version) {
            p.note = "Document changed".into();
            return;
        }
        match result {
            Ok(events) => {
                tracing::info!(count = events.len(), "event results");
                p.events = events;
            }
            Err(e) => p.note = e.into(),
        }
    }
    pub(crate) fn event_label(&self, version: Version, index: usize) -> Option<String> {
        let doc = self.docs.get(&self.panes.get(self.active)?.path)?;
        if doc.version() != version {
            return None;
        }
        let e = doc.timeline()?.events.get(index)?;
        let text = doc.buffer.text();
        let preview = e.preview(text, 112);
        let name = e.name(text).unwrap_or_default();
        Some(if name.is_empty() {
            preview
        } else {
            format!("{name}  ·  {preview}")
        })
    }
    pub(crate) fn choose_event(&mut self, version: Version, index: usize) {
        if !self.panes.is_empty()
            && self.data_mode()
            && let Some(event) = self.current().timeline().and_then(|t| t.events.get(index))
            && let Some(mut loc) = self.active_location(Some(version), event.range())
        {
            loc.range.end = loc.range.start;
            self.select_location(loc);
            self.pane_mut().highlight = None;
        } else {
            self.message = "Document changed".into();
        }
    }
    pub(crate) fn filter_results(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.palette else { return };
        let Kind::Events(version) = p.kind else {
            return;
        };
        if p.busy
            || p.events.is_empty()
            || self.panes.is_empty()
            || self.current().version() != version
        {
            return;
        }
        let ids = std::mem::take(&mut self.palette.as_mut().unwrap().events);
        self.dismiss();
        if let Some(reader) = &mut self.pane_mut().reader
            && let Some(&first) = ids.first()
        {
            reader.filtered = ids;
            reader.filter = Filter::Matching;
            reader.list = Default::default();
            self.choose_event(version, first as usize);
            cx.notify()
        }
    }
}

#[test]
fn all_event_ordinals_and_large_body_matches_are_reachable() {
    let mut input = String::from("{\"role\":\"user\",\"content\":\"now\"}\n");
    input.push_str(&"{\"role\":\"assistant\",\"content\":\"hello\"}\n".repeat(15000));
    input.push_str(&format!(
        "{{\"role\":\"assistant\",\"content\":\"{}测量LARGE end\"}}\n",
        "v".repeat(5 * 65536 - 2)
    ));
    let t = Rope::from_str(&input);
    let schema = Registry::default().detect(&t).unwrap();
    let trace = Timeline::parse(&t, Format::JsonLines, &schema, &|| false).unwrap();
    let stop = Cancel::default();
    let scan = |s| search(&trace, &t, s, &stop);
    let filtered = scan("role:assistant turn:1").unwrap();
    assert_eq!(filtered.len(), 15001);
    assert_eq!(filtered.last(), Some(&15001));
    assert_eq!(scan("#15002").unwrap(), [15001]);
    assert_eq!(scan("测量large").unwrap(), [15001]);
    stop.stop();
    assert!(scan("hello").is_err());
}
