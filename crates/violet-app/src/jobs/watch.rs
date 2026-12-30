//! Filesystem activity is coalesced until the existing debounce timer fires.
//! Only a wakeup enters the bounded result queue. A full queue already has
//! work for the single UI consumer, which checks the latch on every delivery.
use super::{Event, Jobs, Sender};
use crate::{Context, Duration, PathBuf, Violet, ws};
use std::{
    collections::HashSet,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const PATH_LIMIT: usize = 512;

#[derive(Default)]
struct Pending {
    paths: Mutex<HashSet<PathBuf>>,
    wake: AtomicBool,
}

#[derive(Clone, Default)]
pub(super) struct Inbox(Arc<Pending>);

impl Inbox {
    fn push(&self, out: &Sender<Event>, paths: Vec<PathBuf>) {
        let mut pending = self.0.paths.lock().unwrap_or_else(|e| e.into_inner());
        let first = pending.is_empty();
        if paths.is_empty() {
            pending.insert(PathBuf::new());
        }
        for path in paths {
            if pending.len() >= PATH_LIMIT && !pending.contains(&path) {
                // A busy checkout must not pin an unbounded list of names.
                // The empty path requests the same full refresh as F5.
                pending.insert(PathBuf::new());
                break;
            }
            pending.insert(path);
        }
        if first && !pending.is_empty() {
            self.0.wake.store(true, Ordering::Release);
            // Publish first. If try_send finds the channel full, the next
            // queued event will still observe the release above.
            let _ = out.try_send(Event::WatchReady);
        }
    }

    fn arm(&self) -> bool {
        self.0.wake.load(Ordering::Acquire) && self.0.wake.swap(false, Ordering::AcqRel)
    }

    fn take(&self) -> HashSet<PathBuf> {
        std::mem::take(&mut *self.0.paths.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Jobs {
    pub(crate) fn watch(&self) -> Option<ws::RecommendedWatcher> {
        let inbox = self.inbox.clone();
        let out = self.out.clone();
        ws::watch(move |paths| inbox.push(&out, paths)).ok()
    }

    pub(crate) fn rescan(&self) {
        self.inbox.push(&self.out, Vec::new());
    }
}

impl Violet {
    pub(super) fn watch_if_pending(&mut self, cx: &mut Context<Self>) {
        if !self.jobs.inbox.arm() {
            return;
        }
        self.review.paths.invalidate();
        let wait = cx.background_executor().timer(Duration::from_millis(80));
        cx.spawn(async move |this, cx| {
            wait.await;
            let _ = this.update(cx, |v, cx| {
                let paths = v.jobs.inbox.take();
                // A quick-open search may have refilled the cache between
                // the first wake and subsequent entries in this batch.
                v.review.paths.invalidate();
                v.flush_watch(paths, cx);
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_channel::bounded;
    use std::path::Path;

    #[test]
    fn a_full_result_channel_does_not_lose_the_last_file_notification() {
        let (out, events) = bounded(1);
        let inbox = Inbox::default();
        assert!(
            out.try_send(Event::Message("already queued".into()))
                .is_ok()
        );
        inbox.push(&out, vec!["draft.md".into()]);
        assert!(matches!(events.try_recv(), Ok(Event::Message(_))));
        assert!(inbox.arm());
        assert!(events.is_empty());
        assert!(inbox.take().contains(Path::new("draft.md")));
        assert!(!inbox.arm());
    }

    #[test]
    fn one_wake_per_batch_keeps_events_during_the_timer() {
        let (out, events) = bounded(128);
        let inbox = Inbox::default();
        for _ in 0..1000 {
            inbox.push(&out, vec!["a.md".into()]);
        }
        assert!(matches!(events.try_recv(), Ok(Event::WatchReady)));
        assert!(inbox.arm() && events.is_empty());
        inbox.push(&out, vec!["b.md".into(), ".tmp-notes".into()]);
        assert!(!inbox.arm() && events.is_empty());
        let paths = inbox.take();
        assert_eq!(paths.len(), 3);
        assert!(paths.contains(Path::new(".tmp-notes")));
        inbox.push(&out, vec![]);
        assert!(inbox.arm() && inbox.take().contains(Path::new("")));
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn path_pressure_requests_a_bounded_rescan() {
        let (out, events) = bounded(1);
        let inbox = Inbox::default();
        for i in 0..5000 {
            inbox.push(&out, vec![i.to_string().into()]);
        }
        assert!(inbox.arm());
        let paths = inbox.take();
        assert!(paths.contains(Path::new("")));
        assert!(paths.len() <= PATH_LIMIT + 1);
        assert_eq!(events.len(), 1);
    }
}
