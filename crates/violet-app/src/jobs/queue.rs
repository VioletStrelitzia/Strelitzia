//! Foreground I/O and background parsing each have a bounded queue and
//! at most two workers. A single directory listing only needs one of them.
use super::{Event, Job, Receiver, Sender, bounded};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicUsize, Ordering},
};

pub(super) struct Queue {
    send: Sender<Job>,
    receive: Receiver<Job>,
    outstanding: Arc<AtomicUsize>,
    first_id: usize,
    workers: [OnceLock<()>; 2],
    input: Option<Arc<std::sync::Mutex<Option<std::time::Instant>>>>,
}

impl Queue {
    pub fn new(high: bool) -> Self {
        let (send, receive) = bounded(64);
        Self {
            send,
            receive,
            first_id: if high { 0 } else { 2 },
            input: (!high).then(Default::default),
            workers: Default::default(),
            outstanding: Default::default(),
        }
    }

    /// Background churn should not compete with input and preedit. Wait
    /// once per task so even sustained typing cannot starve the queue.
    pub(super) fn input(&self) {
        if let Some(slot) = &self.input
            && let Ok(mut t) = slot.try_lock()
        {
            *t = Some(std::time::Instant::now())
        }
    }
    pub fn is_empty(&self) -> bool {
        self.send.is_empty()
    }

    pub fn submit(&self, job: Job, events: &Sender<Event>) -> bool {
        // Channel length alone misses work already taken by a thread. Count
        // both queued and running jobs before publishing to the channel.
        let prior = self.outstanding.fetch_add(1, Ordering::Relaxed);
        let index = usize::from(self.input.is_none() && prior > 0);
        self.workers[index].get_or_init(|| {
            let events = events.clone();
            let jobs = self.receive.clone();
            let outstanding = self.outstanding.clone();
            let input = self.input.clone();
            std::thread::Builder::new()
                .name(format!("violet-worker-{}", self.first_id + index))
                .stack_size(8 << 20)
                .spawn(move || {
                    while let Ok(job) = jobs.recv_blocking() {
                        if let Some(last) =
                            input.as_ref().and_then(|s| s.lock().ok().and_then(|v| *v))
                        {
                            let delay =
                                std::time::Duration::from_millis(12).saturating_sub(last.elapsed());
                            if !delay.is_zero() {
                                std::thread::sleep(delay)
                            }
                        }
                        let failed =
                            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&events)))
                                .is_err();
                        outstanding.fetch_sub(1, Ordering::Relaxed);
                        if failed {
                            let _ = events
                                .send_blocking(Event::Message("Background job failed".into()));
                        }
                    }
                })
                .expect("file worker");
        });
        if self.send.try_send(job).is_err() {
            self.outstanding.fetch_sub(1, Ordering::Relaxed);
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, time::Duration};

    #[test]
    fn a_busy_worker_does_not_serialize_another_open_or_grow_past_two() {
        let queue = Queue::new(true);
        let (events, rx) = bounded(4);
        let (started, ready) = mpsc::channel();
        let (release, barrier) = bounded::<()>(2);
        for i in 0..2 {
            let (started, barrier) = (started.clone(), barrier.clone());
            let task: Job = Box::new(move |_| {
                started.send(i).unwrap();
                barrier.recv_blocking().unwrap();
            });
            assert!(queue.submit(task, &events));
            assert_eq!(ready.recv_timeout(Duration::from_secs(5)).unwrap(), i);
            assert!(queue.is_empty());
            assert_eq!(queue.workers[1].get().is_some(), i == 1);
        }
        for _ in 0..64 {
            assert!(queue.submit(Box::new(|_| {}), &events));
        }
        assert!(!queue.submit(Box::new(|_| {}), &events));
        assert_eq!(queue.outstanding.load(Ordering::Relaxed), 66);
        release.send_blocking(()).unwrap();
        release.send_blocking(()).unwrap();
        let count = queue.outstanding.clone();
        drop(queue);
        drop(events);
        // Closing the sender drains pending work and releases both receivers.
        assert!(rx.recv_blocking().is_err());
        assert_eq!(count.load(Ordering::Relaxed), 0);
    }
}

// The queue owns at most one scheduled/running closure per document.
// New requests replace only work that has not started.
#[derive(Default)]
struct Slot {
    running: bool,
    next: Option<Job>,
}
#[derive(Default, Clone)]
pub(crate) struct Latest(Arc<std::sync::Mutex<Slot>>);
impl Latest {
    pub fn submit(
        &self,
        jobs: &super::Jobs,
        high: bool,
        job: impl FnOnce(&Sender<Event>) + Send + 'static,
    ) -> bool {
        {
            let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
            slot.next = Some(Box::new(job));
            if slot.running {
                return true;
            }
            slot.running = true;
        }
        let handle = self.clone();
        if jobs.submit(high, move |events| {
            loop {
                let job = {
                    let mut state = handle.0.lock().unwrap_or_else(|e| e.into_inner());
                    let Some(job) = state.next.take() else {
                        state.running = false;
                        break;
                    };
                    job
                };
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(events))).is_err() {
                    let _ = events.try_send(Event::Message("Background job failed".into()));
                }
            }
        }) {
            true
        } else {
            *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Slot::default();
            false
        }
    }
}
#[test]
fn a_busy_document_keeps_only_the_newest_job() {
    use std::{sync::mpsc, time::Duration};
    let (jobs, _rx) = super::Jobs::new();
    let slot = Latest::default();
    let (started, ready) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    let (tx, rx) = mpsc::channel();
    assert!(slot.submit(&jobs, true, move |_| {
        started.send(()).unwrap();
        wait.recv().unwrap();
    }));
    ready.recv_timeout(Duration::from_secs(2)).unwrap();
    for i in 1..=100 {
        let send = tx.clone();
        assert!(slot.submit(&jobs, true, move |_| {
            send.send(i).unwrap();
        }));
    }
    release.send(()).unwrap();
    assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), 100);
    drop(tx);
    assert!(rx.recv_timeout(Duration::from_secs(2)).is_err());
}
