//! JSONL can be scanned in independent ranges. Turn numbering, caller names
//! and call/result links must still be resolved once, in file order.
use super::{Format, Issue, MAX_EVENTS, Schema, Timeline};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
};
use violet_core::Rope;

const LANES: usize = 4;
static BUSY: AtomicBool = AtomicBool::new(false);

struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

impl Timeline {
    pub(super) fn index(
        text: &Rope,
        format: Format,
        schema: &Schema,
        cancel: &(impl Fn() -> bool + Sync),
    ) -> Result<Self, Issue> {
        // Many short records spend most of their time in schema selection.
        // Keep sparse files on one worker until the byte threshold is met.
        let bytes = text.len_bytes();
        if format == Format::JsonLines
            && (1 << 20..=u32::MAX as usize).contains(&bytes)
            && (bytes >= 8 << 20 || text.len_lines() >= 4096)
            && (16..=MAX_EVENTS + 1).contains(&text.len_lines())
            && thread::available_parallelism().is_ok_and(|p| p.get() >= 6)
            && !BUSY.swap(true, Ordering::Acquire)
        {
            let _permit = Permit;
            if let Some(result) = Self::split_lines(text, schema, cancel) {
                return result;
            }
        }
        Self::parse(text, format, schema, cancel)
    }

    fn split_lines(
        text: &Rope,
        schema: &Schema,
        cancel: &(impl Fn() -> bool + Sync),
    ) -> Option<Result<Self, Issue>> {
        // Rope also recognizes Unicode line separators inside JSON strings.
        // Only an actual LF terminator is a safe physical record boundary.
        let len = text.len_bytes();
        let mut cuts = vec![0];
        for i in 1..LANES {
            let line = text.byte_to_line((len / LANES) * i) + 1;
            let offset = text.line_to_byte(line);
            if offset > *cuts.last()? && offset < len && text.byte(offset - 1) == b'\n' {
                cuts.push(offset);
            }
        }
        if cuts.len() == 1 {
            return None;
        }
        cuts.push(len);
        let scan = |start: usize, end: usize| {
            let part = Rope::from(text.byte_slice(start..end));
            match Self::scan(&part, Format::JsonLines, schema, cancel) {
                Err(Issue::Invalid(at)) => Err(Issue::Invalid(start + at)),
                Err(Issue::Empty) => Ok(Self::default()),
                result => result,
            }
        };
        let parts = thread::scope(|s| {
            let mut workers = Vec::with_capacity(cuts.len() - 2);
            for pair in cuts[1..].windows(2) {
                let task = thread::Builder::new()
                    .name("violet-jsonl".into())
                    .spawn_scoped(s, move || scan(pair[0], pair[1]))
                    .ok()?;
                workers.push(task);
            }
            let mut parts = vec![scan(0, cuts[1])];
            for worker in workers {
                parts.push(worker.join().ok()?);
            }
            Some(parts)
        })?;
        Some(Self::merge(text, schema, cancel, cuts, parts))
    }

    fn merge(
        text: &Rope,
        schema: &Schema,
        cancel: &impl Fn() -> bool,
        cuts: Vec<usize>,
        parts: Vec<Result<Self, Issue>>,
    ) -> Result<Self, Issue> {
        let parts = parts.into_iter().collect::<Result<Vec<_>, _>>()?;
        let count = parts.iter().map(|p| p.events.len()).sum::<usize>();
        if count > MAX_EVENTS {
            return Err(Issue::Limit);
        }
        // The first slice is already at the final byte and turn offsets.
        // Grow its allocation in place when possible, instead of keeping a
        // separate full-sized destination alive alongside all four inputs.
        let mut parts = parts.into_iter();
        let mut all = parts.next().ok_or(Issue::Empty)?;
        all.schema = schema.identity();
        let initial = all.events.len();
        all.events.building().reserve_exact(count - initial);
        for (offset, mut part) in cuts.into_iter().skip(1).zip(parts) {
            for block in part.events.building().chunks_mut(1024) {
                if cancel() {
                    return Err(Issue::Cancelled);
                }
                for e in block {
                    e.record += all.records;
                    e.turn += all.turns;
                    e.start += offset as u32;
                    for s in [&mut e.body, &mut e.name, &mut e.link, &mut e.time] {
                        s.rebase(offset as u32);
                    }
                }
            }
            all.records += part.records;
            all.turns += part.turns;
            all.events.building().append(part.events.building());
        }
        all.finish(text, cancel)
    }
}

// A bounded producer/consumer overlap for the initial load only. Workers
// share an immutable prefix of the very same Rope used for edit and save.
use std::sync::{Arc, Mutex, mpsc};
type Segment = (usize, Result<Timeline, Issue>);
pub struct Progressive {
    input: Option<mpsc::SyncSender<(usize, Rope)>>,
    output: mpsc::Receiver<Segment>,
    threads: Vec<thread::JoinHandle<()>>,
    stopped: Arc<AtomicBool>,
    offset: usize,
    expected: usize,
    schema: Arc<Schema>,
    _permit: Permit,
}

impl Drop for Progressive {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        self.input.take();
        for h in self.threads.drain(..) {
            let _ = h.join();
        }
    }
}
impl Progressive {
    pub fn start(
        schema: Arc<Schema>,
        preview: impl Fn(Vec<String>) + Send + Sync + 'static,
    ) -> Option<Self> {
        if thread::available_parallelism().ok()?.get() < 8 || BUSY.swap(true, Ordering::Acquire) {
            return None;
        }
        Self::begin(schema, Arc::new(preview), Permit)
    }
    fn begin(
        schema: Arc<Schema>,
        preview: Arc<dyn Fn(Vec<String>) + Send + Sync>,
        permit: Permit,
    ) -> Option<Self> {
        use std::sync::atomic::AtomicUsize;
        let (tx, rx) = mpsc::sync_channel::<(usize, Rope)>(LANES);
        let work = Arc::new(Mutex::new(rx));
        let (send, output) = mpsc::channel();
        let budget = Arc::new(AtomicUsize::new(0));
        let stopped = Arc::new(AtomicBool::new(false));
        let mut p = Self {
            input: Some(tx),
            output,
            threads: vec![],
            stopped: stopped.clone(),
            offset: 0,
            expected: 0,
            schema: schema.clone(),
            _permit: permit,
        };
        for lane in 0..LANES {
            let (work, stopped, send, schema, preview, budget) = (
                work.clone(),
                stopped.clone(),
                send.clone(),
                schema.clone(),
                preview.clone(),
                budget.clone(),
            );
            let h = thread::Builder::new()
                .name(format!("violet-stream-{lane}"))
                .spawn(move || {
                    let cancelled = || stopped.load(Ordering::Relaxed);
                    loop {
                        let item = work.lock().unwrap().recv();
                        let Ok((start, t)) = item else { break };
                        if cancelled() {
                            break;
                        }
                        let segment =
                            match Timeline::scan(&t, Format::JsonLines, &schema, &cancelled) {
                                Ok(part) => {
                                    let n = part.events.len();
                                    if budget.fetch_add(n, Ordering::Relaxed) + n > MAX_EVENTS {
                                        Err(Issue::Limit)
                                    } else {
                                        if start == 0 && n > 0 && !cancelled() {
                                            preview(
                                                part.events
                                                    .iter()
                                                    .take(10)
                                                    .map(|e| e.preview(&t, 110))
                                                    .collect(),
                                            );
                                        }
                                        Ok(part)
                                    }
                                }
                                Err(Issue::Invalid(pos)) => Err(Issue::Invalid(start + pos)),
                                Err(Issue::Empty) => Ok(Timeline::default()),
                                Err(e) => Err(e),
                            };
                        if send.send((start, segment)).is_err() {
                            break;
                        }
                    }
                })
                .ok()?;
            p.threads.push(h);
        }
        Some(p)
    }
    pub fn matches(&self, schema: &Arc<Schema>) -> bool {
        Arc::ptr_eq(&self.schema, schema)
    }
    fn submit(&mut self, t: &Rope, end: usize) {
        if end <= self.offset {
            return;
        }
        let part = Rope::from(t.byte_slice(self.offset..end));
        if self
            .input
            .as_ref()
            .is_some_and(|q| q.send((self.offset, part)).is_ok())
        {
            self.expected += 1;
            self.offset = end;
        }
    }
    pub fn feed(&mut self, t: &Rope) {
        let step = if self.offset == 0 { 256 << 10 } else { 2 << 20 };
        if t.len_bytes() < self.offset + step {
            return;
        }
        let end = t.line_to_byte(t.len_lines() - 1);
        if end > self.offset && t.byte(end - 1) == b'\n' {
            self.submit(t, end)
        }
    }
    pub fn finish(mut self, t: &Rope, stop: impl Fn() -> bool) -> super::Document {
        let mut doc = super::Document::default();
        if stop() {
            return doc;
        }
        self.submit(t, t.len_bytes());
        self.input.take();
        let mut items = Vec::new();
        while items.len() < self.expected {
            if stop() {
                return doc;
            }
            match self
                .output
                .recv_timeout(std::time::Duration::from_millis(8))
            {
                Ok(item) => items.push(item),
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        }
        let result = if items.len() != self.expected || self.offset != t.len_bytes() {
            Timeline::parse(t, Format::JsonLines, &self.schema, &stop)
        } else {
            items.sort_unstable_by_key(|x| x.0);
            let (cuts, parts) = items.into_iter().unzip();
            Timeline::merge(t, &self.schema, &stop, cuts, parts)
        };
        doc.set_data(t, result.map(super::Model::Timeline));
        doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema() -> Schema {
        serde_json::from_str(
            r#"{
            "title":"test", "records":["$"], "role":["role"],
            "name":["name"], "link":["id"], "time":["time"],
            "parts":[{"path":"content","body":["$"]}]
        }"#,
        )
        .unwrap()
    }

    #[test]
    fn split_jsonl_has_serial_offsets_turns_and_cross_segment_links() {
        let schema = schema();
        let mut src = String::from("\r\n{\"role\":\"user\",\"content\":\"start\"}\r\n");
        for i in 0..96 {
            src.push_str(&format!(
                "{{\"role\":\"call\",\"content\":\"测试 {i} 🪶\",\"name\":\"f\",\"id\":\"{i}\"}}\r\n"
            ));
        }
        src.push_str("\n{\"role\":\"user\",\"content\":[\"part 1\",\"part 2\"]}\n");
        for i in (0..96).rev() {
            src.push_str(&format!(
                "{{\"role\":\"tool\",\"content\":\"result {i}\",\"time\":123,\"id\":\"{i}\"}}\n"
            ));
        }
        let text = Rope::from_str(&src);
        let serial = Timeline::parse(&text, Format::JsonLines, &schema, &|| false).unwrap();
        assert_eq!(serial.pairs, 96);
        assert_eq!(
            Timeline::split_lines(&text, &schema, &|| false).unwrap(),
            Ok(serial)
        );
        assert_eq!(
            Timeline::split_lines(&text, &schema, &|| true).unwrap(),
            Err(Issue::Cancelled)
        );
        src.push_str("{\"role\":}");
        let damaged = Rope::from_str(&src);
        assert_eq!(
            Timeline::split_lines(&damaged, &schema, &|| false).unwrap(),
            Timeline::parse(&damaged, Format::JsonLines, &schema, &|| false)
        );
    }

    #[test]
    fn unicode_separators_are_not_record_boundaries() {
        let src = format!(
            "{{\"role\":\"user\",\"content\":\"{}\"}}\n",
            "中\u{2028}".repeat(200)
        );
        let text = Rope::from_str(&src);
        assert!(Timeline::split_lines(&text, &schema(), &|| false).is_none());
        assert_eq!(
            Timeline::parse(&text, Format::JsonLines, &schema(), &|| false)
                .unwrap()
                .turns,
            1
        );
    }

    #[test]
    fn progressive_matches_complete_index_width_edits_and_malformed_tail() {
        use super::super::super::Model;
        use crate::{Document, Pending};
        use violet_core::{Buffer, Selection};
        let schema = Arc::new(schema());
        let src = (0..7000)
            .map(|i| {
                format!(
                    r#"{{"role":"user","content":"row{i} 🪶 \u2028 more"}}{}"#,
                    "\r\n"
                )
            })
            .collect::<String>();
        let mut text = Rope::new();
        let seen = Arc::new(AtomicBool::new(false));
        let seen_in = seen.clone();
        let Some(mut stream) = Progressive::start(schema.clone(), move |preview| {
            seen_in.store(!preview.is_empty(), Ordering::Release)
        }) else {
            return;
        };
        for group in src.lines().collect::<Vec<_>>().chunks(670) {
            text.append(Rope::from_str(&(group.join("\r\n") + "\r\n")));
            stream.feed(&text);
        }
        let mut doc = stream.finish(&text, || false);
        assert!(seen.load(Ordering::Acquire));
        let mut buf = Buffer::new(text);
        let original = doc.snapshot().unwrap();
        let Model::Timeline(t) = &original.model else {
            panic!()
        };
        assert_eq!(
            t,
            &Timeline::parse(buf.text(), Format::JsonLines, &schema, &|| false).unwrap()
        );
        for i in 0..17 {
            let Model::Timeline(t) = &doc.snapshot().unwrap().model else {
                panic!()
            };
            let e = &t.events[i * 397];
            let range = e.range();
            let mut sel = vec![Selection {
                anchor: range.start,
                head: range.end,
            }];
            let lines = buf.text().len_lines();
            let edits = buf.replace(&mut sel, &format!("\"{}\"", "好".repeat(i + 1)));
            let mut pending = Pending::default();
            pending.record(buf.text(), lines, &edits);
            doc = Document::for_trajectory(
                Format::JsonLines,
                buf.text(),
                &schema,
                Some((&doc, &pending)),
                false,
                || false,
            );
            let Model::Timeline(now) = &doc.snapshot().unwrap().model else {
                panic!()
            };
            assert_eq!(
                now,
                &Timeline::parse(buf.text(), Format::JsonLines, &schema, &|| false).unwrap()
            );
        }
        if let Some(mut stream) = Progressive::start(schema.clone(), |_| {}) {
            stream.feed(buf.text());
            let mut broken = buf.text().clone();
            broken.insert(broken.len_chars(), "{\"role\":}");
            let doc = stream.finish(&broken, || false);
            let Err(err) = doc.data.as_deref().unwrap() else {
                panic!("invalid tail accepted")
            };
            assert_eq!(
                *err,
                Timeline::parse(&broken, Format::JsonLines, &schema, &|| false).unwrap_err()
            );
        }
    }
    #[test]
    fn ambiguous_ids_release_their_budget_before_later_pairs() {
        // Two calls share the largest permitted ID. A result consumes the
        // ambiguity without associating either call. Repeat past MAX_IDS.
        let id = "x".repeat(510);
        let call = format!("{{\"role\":\"call\",\"id\":\"{id}\",\"content\":\"?\"}}\n");
        let result = format!("{{\"role\":\"tool\",\"id\":\"{id}\",\"content\":\"!\"}}\n");
        let input = format!(
            "{call}{call}{result}{{\"role\":\"call\",\"id\":\"tail\",\"content\":\"?\"}}\n\
             {{\"role\":\"tool\",\"id\":\"t\\u0061il\",\"content\":\"!\"}}\n"
        );
        let text = Rope::from_str(&input);
        let mut trace = Timeline::scan(&text, Format::JsonLines, &schema(), &|| false).unwrap();
        let suffix = trace.events.building().split_off(3);
        let duplicate = trace.events.building().clone();
        // Reuse spans in this association-only test to avoid a large fixture.
        for _ in 0..super::super::MAX_IDS / id.len() {
            trace.events.building().extend_from_slice(&duplicate);
        }
        let tail = trace.events.len();
        trace.events.building().extend(suffix);
        trace.associate(&text, &|| false).unwrap();
        assert!(trace.events.iter().take(tail).all(|e| e.pair.is_none()));
        assert_eq!(trace.events[tail + 1].pair, Some(tail as u32));
        assert_eq!(trace.pairs, 1);
    }
}
