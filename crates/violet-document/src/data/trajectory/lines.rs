//! JSONL can be scanned in independent ranges. Turn numbering, caller names
//! and call/result links must still be resolved once, in file order.
use super::{Format, Issue, MAX_EVENTS, Schema, Span, Timeline};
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

impl Span {
    fn rebase(&mut self, offset: u32) {
        if self.b != 0 {
            self.a += offset;
            self.b += offset;
        }
    }
}

impl Timeline {
    pub(super) fn index(
        text: &Rope,
        format: Format,
        schema: &Schema,
        cancel: &(impl Fn() -> bool + Sync),
    ) -> Result<Self, Issue> {
        if format == Format::JsonLines
            && (8 << 20..=u32::MAX as usize).contains(&text.len_bytes())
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
        let mut all = Self {
            schema: schema.identity(),
            events: Vec::with_capacity(count),
            ..Self::default()
        };
        for (offset, mut part) in cuts.into_iter().zip(parts) {
            for block in part.events.chunks_mut(1024) {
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
            all.events.append(&mut part.events);
        }
        all.finish(text, cancel)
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
}
