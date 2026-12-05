//! Cancellation and settings-commit ownership for asynchronous audio requests.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

use anyhow::Result;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) struct PendingReply<T> {
    response: std::sync::mpsc::Receiver<std::result::Result<T, String>>,
    deadline: std::sync::Arc<RequestDeadline>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl<T> PendingReply<T> {
    pub(crate) fn new(
        response: std::sync::mpsc::Receiver<std::result::Result<T, String>>,
        deadline: std::sync::Arc<RequestDeadline>,
    ) -> Self {
        Self { response, deadline }
    }

    pub(crate) fn try_recv(
        &self,
    ) -> std::result::Result<std::result::Result<T, String>, std::sync::mpsc::TryRecvError> {
        self.response.try_recv()
    }

    pub(crate) fn expired(&self) -> bool {
        self.deadline.expired()
    }

    pub(crate) fn cancel(&self) -> bool {
        self.deadline.cancel()
    }
}

const WAITING: u8 = 0;
const CANCELLED: u8 = 1;
const COMMITTING: u8 = 2;

pub(crate) struct RequestDeadline {
    deadline: Instant,
    phase: AtomicU8,
}

impl RequestDeadline {
    pub(crate) fn new(deadline: Instant) -> Self {
        Self {
            deadline,
            phase: AtomicU8::new(WAITING),
        }
    }

    fn expired_at(&self, now: Instant) -> bool {
        now >= self.deadline || self.phase.load(Ordering::Acquire) == CANCELLED
    }

    pub(crate) fn expired(&self) -> bool {
        self.expired_at(Instant::now())
    }

    pub(crate) fn cancel(&self) -> bool {
        self.phase
            .compare_exchange(WAITING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
            || self.phase.load(Ordering::Acquire) == CANCELLED
    }

    pub(crate) fn begin_commit(&self) -> Result<()> {
        anyhow::ensure!(
            !self.expired()
                && self
                    .phase
                    .compare_exchange(WAITING, COMMITTING, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok(),
            "Audio request expired"
        );
        Ok(())
    }

    pub(crate) fn commit<T>(&self, save: impl FnOnce() -> Result<T>) -> Result<T> {
        self.begin_commit()?;
        save()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize};
    use std::sync::{mpsc, Arc, Barrier};
    use std::thread;
    use std::time::Duration;

    fn pending() -> RequestDeadline {
        RequestDeadline::new(Instant::now() + Duration::from_secs(120))
    }

    #[test]
    fn cancellation_before_commit_prevents_the_save() {
        let request = pending();
        let mut saved = false;
        assert!(!request.expired());
        assert!(request.cancel());
        assert!(request.cancel());
        assert!(request.expired());
        assert!(request
            .commit(|| {
                saved = true;
                Ok(())
            })
            .is_err());
        assert!(!saved);
    }

    #[test]
    fn expiry_without_explicit_cancellation_prevents_the_save() {
        let request = RequestDeadline::new(Instant::now() - Duration::from_secs(1));
        let mut saved = false;
        assert!(request
            .commit(|| {
                saved = true;
                Ok(())
            })
            .is_err());
        assert!(!saved);
    }

    #[test]
    fn late_worker_result_cannot_overwrite_newer_settings_after_cancellation() {
        let request = Arc::new(pending());
        let settings = Arc::new(AtomicUsize::new(10));
        let (entered, lookup_started) = mpsc::channel();
        let (release, lookup_finished) = mpsc::channel();
        let worker_request = Arc::clone(&request);
        let worker_settings = Arc::clone(&settings);
        let worker = thread::spawn(move || {
            entered.send(()).unwrap();
            lookup_finished
                .recv_timeout(Duration::from_secs(10))
                .unwrap();
            worker_request.commit(|| {
                worker_settings.store(20, Ordering::SeqCst);
                Ok(())
            })
        });
        lookup_started
            .recv_timeout(Duration::from_secs(10))
            .unwrap();
        assert!(request.cancel());
        // The engine can accept a newer setting once cancellation wins.
        settings.store(30, Ordering::SeqCst);
        release.send(()).unwrap();
        assert!(worker.join().unwrap().is_err());
        assert_eq!(settings.load(Ordering::SeqCst), 30);
    }

    #[test]
    fn timeout_after_save_starts_cannot_cancel_commit_ownership() {
        let request = Arc::new(pending());
        let saved = Arc::new(AtomicBool::new(false));
        let (entered, save_started) = mpsc::channel();
        let (release, finish_save) = mpsc::channel();
        let worker_request = Arc::clone(&request);
        let worker_saved = Arc::clone(&saved);
        let worker = thread::spawn(move || {
            worker_request.commit(|| {
                entered.send(()).unwrap();
                finish_save.recv_timeout(Duration::from_secs(10)).unwrap();
                worker_saved.store(true, Ordering::SeqCst);
                Ok(())
            })
        });
        save_started.recv_timeout(Duration::from_secs(10)).unwrap();
        // Advance the observed deadline deterministically; no timing sleeps.
        assert!(request.expired_at(request.deadline + Duration::from_secs(1)));
        assert!(!request.cancel());
        // A false cancellation result tells the engine to keep writes serialized.
        assert!(!saved.load(Ordering::SeqCst));
        assert!(request.commit(|| Ok(())).is_err());
        release.send(()).unwrap();
        worker.join().unwrap().unwrap();
        assert!(saved.load(Ordering::SeqCst));
        assert!(!request.cancel());
    }

    #[test]
    fn concurrent_cancellation_and_commit_have_one_winner() {
        for _ in 0..32 {
            let request = Arc::new(pending());
            let start = Arc::new(Barrier::new(2));
            let saved = Arc::new(AtomicBool::new(false));
            let worker_request = Arc::clone(&request);
            let worker_start = Arc::clone(&start);
            let worker_saved = Arc::clone(&saved);
            let worker = thread::spawn(move || {
                worker_start.wait();
                worker_request.commit(|| {
                    worker_saved.store(true, Ordering::SeqCst);
                    Ok(())
                })
            });
            start.wait();
            let cancelled = request.cancel();
            let committed = worker.join().unwrap().is_ok();
            assert_ne!(cancelled, committed);
            assert_eq!(saved.load(Ordering::SeqCst), committed);
        }
    }
}
