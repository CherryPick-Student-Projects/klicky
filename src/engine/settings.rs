//! One bounded settings/PCM owner. Only the engine activates prepared settings.
use super::{audio_backend, PlaybackControl};
use crate::audio_request::RequestDeadline;
use crate::{config, ipc, SoundPack};
use anyhow::{bail, Context, Result};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc, Arc,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(super) enum Change {
    Pack(String),
    Volume(f32),
}
pub(super) enum Prepared {
    Pack(config::Config, Arc<SoundPack>),
    Volume(config::Config),
}
struct Job {
    change: Change,
    config: config::Config,
    deadline: Arc<RequestDeadline>,
}
struct Active {
    request: Option<ipc::Request>,
    deadline: Arc<RequestDeadline>,
}
// The active pack plus at most two packs awaiting source release.
const MAX_RETAINED: usize = 3;
struct RetainedPack {
    pack: Arc<SoundPack>,
    internal: HashMap<usize, usize>,
}
impl RetainedPack {
    fn new(pack: Arc<SoundPack>) -> Self {
        let mut internal = HashMap::new();
        for samples in pack.samples.values() {
            *internal.entry(Arc::as_ptr(samples) as usize).or_default() += 1;
        }
        Self { pack, internal }
    }
    fn ready(&self) -> bool {
        Arc::strong_count(&self.pack) == 1
            && self.pack.samples.values().all(|samples| {
                Arc::strong_count(samples) <= self.internal[&(Arc::as_ptr(samples) as usize)]
            })
    }
}
pub(super) struct Worker {
    jobs: Option<mpsc::SyncSender<Job>>,
    results: mpsc::Receiver<std::result::Result<Prepared, String>>,
    active: Option<Active>,
    retained: Arc<AtomicUsize>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub(super) fn spawn(roots: Vec<PathBuf>, initial: Arc<SoundPack>) -> Result<Self> {
        let (jobs, receive) = mpsc::sync_channel::<Job>(1);
        let (reply, results) = mpsc::sync_channel(1);
        let retained = Arc::new(AtomicUsize::new(1));
        let count = Arc::clone(&retained);
        let thread = thread::Builder::new()
            .name("klicky-settings".into())
            .spawn(move || {
                let mut packs = vec![RetainedPack::new(initial)];
                loop {
                    packs.retain(|pack| !pack.ready());
                    count.store(packs.len(), Ordering::Release);
                    let job = if packs.len() > 1 {
                        match receive.recv_timeout(Duration::from_millis(100)) {
                            Ok(job) => job,
                            Err(mpsc::RecvTimeoutError::Timeout) => continue,
                            Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match receive.recv() {
                            Ok(job) => job,
                            Err(_) => break,
                        }
                    };
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        prepare(
                            job.change,
                            &job.config,
                            &roots,
                            &job.deadline,
                            config::Config::save,
                        )
                    }))
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("Settings worker panicked")))
                    .map_err(|error| format!("{error:#}"));
                    if let Ok(Prepared::Pack(_, pack)) = &result {
                        packs.push(RetainedPack::new(Arc::clone(pack)));
                        count.store(packs.len(), Ordering::Release);
                    }
                    if reply.send(result).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            jobs: Some(jobs),
            results,
            active: None,
            retained,
            thread: Some(thread),
        })
    }
    pub(super) fn cancel(&self) {
        if let Some(active) = &self.active {
            active.deadline.cancel();
        }
    }
    pub(super) fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub(super) fn submit(
        &mut self,
        mut request: ipc::Request,
        config: &config::Config,
    ) -> Result<()> {
        anyhow::ensure!(!self.busy(), "Settings worker is busy");
        let change = match &request.command {
            ipc::Command::Switch { pack } => {
                if self.retained.load(Ordering::Acquire) >= MAX_RETAINED {
                    let _ = request.reject(
                        "Previous sound packs are still finishing; retry the pack switch shortly",
                    );
                    return Ok(());
                }
                Change::Pack(pack.clone())
            }
            ipc::Command::Volume { level } => Change::Volume(*level),
            _ => bail!("Unexpected settings command"),
        };
        let deadline = Arc::new(RequestDeadline::new(
            Instant::now() + Duration::from_secs(2),
        ));
        self.jobs
            .as_ref()
            .context("Settings worker is stopping")?
            .try_send(Job {
                change,
                config: config.clone(),
                deadline: Arc::clone(&deadline),
            })
            .context("Settings worker is unavailable")?;
        self.active = Some(Active {
            request: Some(request),
            deadline,
        });
        Ok(())
    }
    pub(super) fn poll(
        &mut self,
        config: &mut config::Config,
        pack: &mut Arc<SoundPack>,
        player: &mut audio_backend::Player,
        playback: &mut PlaybackControl,
    ) -> Result<()> {
        let Some(active) = &mut self.active else {
            return Ok(());
        };
        match self.results.try_recv() {
            Ok(result) => {
                let active = self.active.take().expect("active settings request");
                match result {
                    Ok(prepared) => {
                        player.clear();
                        match prepared {
                            Prepared::Pack(next, next_pack) => {
                                *config = next;
                                *pack = next_pack;
                            }
                            Prepared::Volume(next) => *config = next,
                        }
                        player.set_volume(config.volume);
                        playback.accept_events_since = Instant::now();
                        if let Some(mut request) = active.request {
                            let _ = request.acknowledge();
                        }
                    }
                    Err(error) => {
                        if let Some(mut request) = active.request {
                            let _ = request.reject(error);
                        }
                    }
                }
            }
            Err(mpsc::TryRecvError::Empty)
                if active.deadline.expired() && active.request.is_some() =>
            {
                let message = if active.deadline.cancel() {
                    "Settings preparation timed out"
                } else {
                    "Settings request timed out while saving; outcome is unknown, check status"
                };
                if let Some(mut request) = active.request.take() {
                    let _ = request.reject(message);
                }
            }
            Err(mpsc::TryRecvError::Empty) => (),
            Err(mpsc::TryRecvError::Disconnected) => {
                if let Some(mut request) = active.request.take() {
                    let _ = request.reject("Settings worker stopped");
                }
                bail!("Settings worker stopped");
            }
        }
        Ok(())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
        // Audio and the engine's active-pack handle must already be released.
        // Close/drain completions while the worker still retains every pack.
        let (_, closed) = mpsc::sync_channel(1);
        drop(std::mem::replace(&mut self.results, closed));
        self.jobs.take();
        // Keep lifecycle ownership until any save that already began has finished.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
pub(super) fn prepare(
    change: Change,
    config: &config::Config,
    roots: &[PathBuf],
    deadline: &RequestDeadline,
    persist: impl FnOnce(&config::Config) -> Result<()>,
) -> Result<Prepared> {
    anyhow::ensure!(!deadline.expired(), "Settings preparation expired");
    let mut next = config.clone();
    match change {
        Change::Pack(name) => {
            let path = config::resolve_sound_pack(&name, roots).with_context(|| {
                format!(
                    "Sound pack '{name}' not found. Run 'klicky list' to see available sound packs."
                )
            })?;
            let pack = SoundPack::load_for_playback(&path, &|| deadline.expired())?;
            next.sound_pack = name;
            deadline.commit(|| persist(&next))?;
            Ok(Prepared::Pack(next, Arc::new(pack)))
        }
        Change::Volume(level) => {
            anyhow::ensure!(
                level.is_finite() && (0.0..=1.0).contains(&level),
                "Volume must be between 0.0 and 1.0"
            );
            next.volume = level;
            deadline.commit(|| persist(&next))?;
            Ok(Prepared::Volume(next))
        }
    }
}
