//! One bounded filesystem worker. Only the engine activates prepared settings.
use super::{audio_backend, PlaybackControl};
use crate::audio_request::RequestDeadline;
use crate::{config, ipc, SoundPack};
use anyhow::{bail, Context, Result};
use std::path::PathBuf;
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(super) enum Change {
    Pack(String),
    Volume(f32),
}
pub(super) enum Prepared {
    Pack(config::Config, SoundPack),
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
pub(super) struct Worker {
    jobs: Option<mpsc::SyncSender<Job>>,
    results: mpsc::Receiver<std::result::Result<Prepared, String>>,
    active: Option<Active>,
    thread: Option<JoinHandle<()>>,
}
impl Worker {
    pub(super) fn spawn(roots: Vec<PathBuf>) -> Result<Self> {
        let (jobs, receive) = mpsc::sync_channel::<Job>(1);
        let (reply, results) = mpsc::sync_channel(1);
        let thread = thread::Builder::new()
            .name("klicky-settings".into())
            .spawn(move || {
                while let Ok(job) = receive.recv() {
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
                    if reply.try_send(result).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            jobs: Some(jobs),
            results,
            active: None,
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
    pub(super) fn submit(&mut self, request: ipc::Request, config: &config::Config) -> Result<()> {
        anyhow::ensure!(!self.busy(), "Settings worker is busy");
        let change = match &request.command {
            ipc::Command::Switch { pack } => Change::Pack(pack.clone()),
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
        pack: &mut SoundPack,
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
            let path = config::resolve_sound_pack(&name, roots)
                .with_context(|| format!("sound pack '{name}' not found"))?;
            let pack = SoundPack::load_cancellable(&path, &|| deadline.expired())?;
            next.sound_pack = name;
            deadline.commit(|| persist(&next))?;
            Ok(Prepared::Pack(next, pack))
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
