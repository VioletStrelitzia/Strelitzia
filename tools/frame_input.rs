//! Linux X11 only. Drain the input batch before opening the GPUI frame.
//! A timer still services animations, background work and throttled input.
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct InputGate {
    input: bool,
    scheduled: bool,
    last_present: Option<Instant>,
    retime: bool,
}

impl InputGate {
    pub(crate) fn input(&mut self) {
        self.input = true;
    }

    pub(crate) fn schedule(&mut self) {
        self.scheduled |= self.input;
    }

    pub(crate) fn drain(&mut self, period: Option<Duration>, now: Instant) -> bool {
        self.input = false;
        let requested = std::mem::take(&mut self.scheduled);
        let Some(period) = period else { return false };
        requested
            && self
                .last_present
                .is_none_or(|last| now.saturating_duration_since(last) >= period)
    }

    // Only a successful submission borrows the next periodic refresh.
    pub(crate) fn presented(&mut self, started: Instant) {
        self.last_present = Some(started);
    }

    // Only move the timer after a real, out-of-band submission. Retiming
    // normal ticks would add the layout time to every refresh period.
    pub(crate) fn finish_wake(&mut self, batch: Instant) {
        self.retime |= self.last_present.is_some_and(|t| t >= batch);
    }

    pub(crate) fn timer(&mut self, period: Duration, now: Instant) -> Option<Instant> {
        if !std::mem::take(&mut self.retime) {
            return None;
        }
        let due = self.last_present? + period;
        // The normal timer is phase locked. Allow its usual small scheduling
        // jitter without accumulating it over a long sequence of frames.
        (due > now + Duration::from_micros(500)).then_some(due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_the_batch_and_leaves_the_following_frame_to_the_timer() {
        let mut gate = InputGate::default();
        let start = Instant::now();
        let tick = Duration::from_millis(16);
        for _ in 0..20 {
            gate.input();
            gate.schedule();
        }
        assert!(gate.drain(Some(tick), start));
        assert!(!gate.drain(Some(tick), start));
        gate.presented(start);
        gate.finish_wake(start);
        gate.input();
        gate.schedule();
        assert!(!gate.drain(Some(tick), start + tick / 2));
        assert_eq!(gate.timer(tick, start + tick / 2), Some(start + tick));
        assert_eq!(gate.timer(tick, start + tick), None);
        gate.input();
        gate.schedule();
        assert!(gate.drain(Some(tick), start + tick));
    }

    #[test]
    fn ordinary_ticks_stay_phase_locked_even_after_a_slow_layout() {
        let mut gate = InputGate::default();
        let start = Instant::now();
        let tick = Duration::from_millis(16);
        gate.presented(start + tick / 4);
        assert_eq!(gate.timer(tick, start + tick), None);
        gate.finish_wake(start + tick);
        assert_eq!(gate.timer(tick, start + tick), None);
    }

    #[test]
    fn hidden_clean_and_background_windows_never_wake_early() {
        let mut gate = InputGate::default();
        let start = Instant::now();
        let period = Some(Duration::from_millis(8));
        gate.schedule();
        assert!(!gate.drain(period, start));
        gate.input();
        assert!(!gate.drain(period, start));
        gate.input();
        gate.schedule();
        assert!(!gate.drain(None, start));
        assert!(!gate.drain(period, start));
    }
}
