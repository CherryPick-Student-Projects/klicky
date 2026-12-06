//! Owned supplementary capture. Failure never stops the primary key listener.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use anyhow::Result;

#[cfg(target_os = "macos")]
mod macos;

pub(crate) struct Listener {
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Listener {
    #[cfg(target_os = "macos")]
    pub(crate) fn spawn(sender: crate::listener::BoundedKeySender) -> std::io::Result<Self> {
        Self::spawn_with(move || macos::Tap::open(sender))
    }

    fn spawn_with<T: Tap + 'static>(
        open: impl FnOnce() -> Result<T> + Send + 'static,
    ) -> std::io::Result<Self> {
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&stopping);
        let worker = thread::Builder::new()
            .name("klicky-media-keys".into())
            .spawn(move || {
                if let Err(error) = capture(&stop, open) {
                    eprintln!("Supplementary media-key listener unavailable: {error:#}; ordinary-key playback continues. Restart Klicky to retry. Check input permissions if needed.");
                }
            })?;
        Ok(Self {
            stopping,
            worker: Some(worker),
        })
    }

    pub(crate) fn request_stop(&self) {
        self.stopping.store(true, Ordering::Release);
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.request_stop();
        if self
            .worker
            .take()
            .is_some_and(|worker| worker.join().is_err())
        {
            eprintln!("Supplementary media-key listener panicked during shutdown");
        }
    }
}

trait Tap {
    /// Return after a bounded run-loop interval, including when there is no input.
    fn poll(&mut self) -> Result<()>;
}

fn capture<T: Tap>(stopping: &AtomicBool, open: impl FnOnce() -> Result<T>) -> Result<()> {
    if stopping.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut tap = open()?;
    while !stopping.load(Ordering::Acquire) {
        tap.poll()?;
    }
    Ok(())
}
