//! Local JSONL edits. Re-prove the record's binding to the schema before
//! keeping old event identities. A changed structure always takes the full path.
use super::{Event, Format, Kind, Model, Schema, Span, Timeline};
use crate::Pending;
use crate::data::Snapshot;
use violet_core::{Rope, line_range};

impl Span {
    fn adjust(&mut self, end: u32, delta: i32) -> Option<()> {
        if self.a >= end {
            self.a = self.a.checked_add_signed(delta)?
        }
        if self.b >= end {
            self.b = self.b.checked_add_signed(delta)?
        }
        Some(())
    }
}

impl Event {
    fn shift(&mut self, end: u32, delta: i32) -> Option<()> {
        if self.start >= end {
            self.start = self.start.checked_add_signed(delta)?
        }
        self.body.adjust(end, delta)?;
        self.name.adjust(end, delta)?;
        self.link.adjust(end, delta)?;
        self.time.adjust(end, delta)
    }

    fn matches_local(&self, local: &Self, offset: u32, edited: Span, delta: i32) -> Option<()> {
        let mut shifted = self.clone();
        shifted.shift(edited.b, delta)?;
        if self.fallback != local.fallback
            || self.kind != local.kind
            || self.role != local.role
            || shifted.start != local.start.checked_add(offset)?
            || shifted.body.a != local.body.a.checked_add(offset)?
            || shifted.body.b != local.body.b.checked_add(offset)?
        {
            return None;
        }
        for (field, moved, relative) in [
            (self.link, shifted.link, local.link),
            (self.name, shifted.name, local.name),
            (self.time, shifted.time, local.time),
        ] {
            // A result can inherit a name from a call on an earlier line.
            if field.b != 0 && field.b <= offset && relative.b == 0 {
                continue;
            }
            if field.a < edited.b && field.b > edited.a {
                return None;
            }
            let base = if relative.b == 0 { 0 } else { offset };
            if moved.a != relative.a.checked_add(base)?
                || moved.b != relative.b.checked_add(base)?
            {
                return None;
            }
        }
        Some(())
    }
}

impl Timeline {
    pub(super) fn update_line(
        prior: &Snapshot,
        pending: &Pending,
        t: &Rope,
        schema: &Schema,
        cancelled: &impl Fn() -> bool,
    ) -> Option<Self> {
        let Model::Timeline(old) = &prior.model else {
            return None;
        };
        if t.is_instance(&prior.source) {
            return Some(old.clone());
        }
        let (left, right) = pending.unchanged?;
        let i = old.locate(left);
        let event = &old.events[i];
        let span = event.range();
        let n = prior.source.len_bytes();
        if !event.single_line
            || event.fallback
            || event.kind != Kind::String
            || left < span.start
            || n.checked_sub(right)? > span.end
            || left > t.len_bytes().checked_sub(right)?
            || cancelled()
        {
            return None;
        }
        let delta = i32::try_from(t.len_bytes() as isize - n as isize).ok()?;
        let end = span.end.checked_add_signed(delta as isize)?;
        // No shape changes, string breakout, additional records or hidden
        // newlines can be accepted solely from the edit's byte counts.
        let raw = t.get_byte_slice(span.start..end)?;
        if raw.len_bytes() > super::EDIT_LIMIT
            || raw.get_byte(0) != Some(b'"')
            || raw.get_byte(raw.len_bytes().checked_sub(1)?) != Some(b'"')
        {
            return None;
        }
        serde_json::from_str::<String>(&raw.to_string()).ok()?;
        let line = line_range(t, t.byte_to_line(span.start));
        if line.start > event.start as usize || line.end < end || line.len() > 1 << 20 {
            return None;
        }
        let one = Rope::from(t.byte_slice(line.clone()));
        let parsed = Self::parse(&one, Format::JsonLines, schema, cancelled).ok()?;
        let first = old.events.partition_point(|s| s.record < event.record);
        let last = old.events.partition_point(|s| s.record <= event.record);
        if parsed.records != 1 || last - first != parsed.events.len() {
            return None;
        }
        let offset = u32::try_from(line.start).ok()?;
        // A sibling earlier in the row can refer to metadata after this field.
        // Check every binding, then move all spans starting at the row boundary.
        for (prior, local) in old.events[first..last].iter().zip(&parsed.events) {
            prior.matches_local(local, offset, event.body, delta)?;
        }
        let mut next = old.clone();
        if delta != 0 {
            for block in next.events[first..].chunks_mut(1024) {
                if cancelled() {
                    return None;
                }
                for e in block {
                    e.shift(event.body.b, delta)?;
                }
            }
        }
        Some(next)
    }
}
