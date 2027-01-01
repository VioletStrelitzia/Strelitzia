//! Local JSONL edits. Re-prove the record's binding to the schema before
//! keeping old event identities. A changed structure always takes the full path.
use super::{Format, Kind, Model, Schema, Timeline};
use crate::Pending;
use crate::data::Snapshot;
use violet_core::{Rope, line_range};

impl Timeline {
    pub(super) fn update_line(
        prior: &Snapshot,
        pending: &Pending,
        t: &Rope,
        schema: &Schema,
        cancelled: &dyn Fn() -> bool,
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
        // The row parser below already validates controls, quote balance
        // and the exact new body span. Only escaped strings also need
        // serde's surrogate-pair validation before reusing a timeline.
        if raw.chunks().any(|chunk| chunk.contains('\\')) {
            let value: std::borrow::Cow<'_, str> = raw.into();
            serde_json::from_str::<String>(&value).ok()?;
        }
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
        for (prior, local) in old
            .events
            .iter()
            .skip(first)
            .take(last - first)
            .zip(&parsed.events)
        {
            prior.matches_local(local, offset, event.body, delta)?;
        }
        let mut next = old.clone();
        next.events = old.events.moved(first, event.body, delta, cancelled)?;
        Some(next)
    }
}
