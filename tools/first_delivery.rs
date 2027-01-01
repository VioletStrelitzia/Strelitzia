//! Presentation feedback follows a particular commit. A successful swap
//! may be superseded before scanout. Observe naturally occurring commits on
//! the same surface until delivery, without requesting another redraw.
use std::sync::{
    OnceLock,
    atomic::{AtomicU32, Ordering},
};

const LIMIT: u32 = 8;

pub(crate) struct Tracker<T> {
    surface: OnceLock<T>,
    issued: AtomicU32,
    stream: bool,
}

impl<T: PartialEq + Clone> Tracker<T> {
    pub(crate) fn new(stream: bool) -> Self {
        Self {
            surface: OnceLock::new(),
            issued: AtomicU32::new(0),
            stream,
        }
    }

    pub(crate) fn submit(&self, id: impl FnOnce() -> T) -> Option<u32> {
        // Feedback may arrive later than the next frame submission. Each
        // outstanding request gets its own ticket. The counter publishes
        // no other state, and OnceLock owns the primary surface identity.
        let limit = if self.stream { 4096 } else { LIMIT };
        if self.issued.load(Ordering::Relaxed) >= limit {
            return None;
        }
        let id = id();
        if self.surface.get_or_init(|| id.clone()) != &id {
            return None;
        }
        self.issued
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < limit).then_some(n + 1)
            })
            .ok()
            .map(|n| n + 1)
    }

    pub(crate) fn presented(&self) {
        if !self.stream {
            self.issued.store(LIMIT, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discard_and_late_delivery_do_not_create_more_work() {
        let probe = Tracker::new(false);
        assert_eq!(probe.submit(|| 3), Some(1));
        // A second commit can arrive before the first is discarded.
        assert_eq!(probe.submit(|| 3), Some(2));
        assert_eq!(probe.submit(|| 6), None);
        assert_eq!(probe.submit(|| 3), Some(3));
        probe.presented();
        assert_eq!(
            probe.submit(|| panic!("no window lookup after success")),
            None
        );
    }

    #[test]
    fn interaction_trace_keeps_distinct_bounded_tickets() {
        let probe = Tracker::new(true);
        for n in 1..=4096 {
            assert_eq!(probe.submit(|| 2), Some(n));
            probe.presented();
            assert_eq!(probe.submit(|| 3), None);
        }
        assert_eq!(probe.submit(|| 2), None);
    }

    #[test]
    fn missing_feedback_has_a_hard_limit() {
        let probe = Tracker::new(false);
        for n in 1..=LIMIT {
            assert_eq!(probe.submit(|| 42), Some(n));
        }
        assert_eq!(probe.submit(|| 42), None);
    }
}
