//! One blocking pack/configuration worker; the engine remains the sole activator.
use std::collections::HashMap;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{HANDLE, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use ::windows::Win32::System::Threading::WaitForSingleObject;
use anyhow::{bail, Context, Result};
use crossbeam_channel::{bounded, never, select_biased, Receiver, Sender};

use super::{ConfigStore, Paths};
use crate::{Config, SoundPack};

#[derive(Clone, Debug)]
pub enum Change {
    Bootstrap,
    Switch(String),
    Volume(f32),
    Output(crate::audio::OutputPreference),
    Outputs,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Preparing,
    Persisting,
    Finished,
}

#[derive(Clone)]
pub struct Ticket {
    cancelled: Arc<AtomicBool>,
    phase: Arc<AtomicU8>,
}
impl Ticket {
    pub(super) fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
            phase: Arc::new(AtomicU8::new(0)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
    pub fn phase(&self) -> Phase {
        match self.phase.load(Ordering::Acquire) {
            0 => Phase::Preparing,
            1 => Phase::Persisting,
            _ => Phase::Finished,
        }
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

pub enum PlaybackChange {
    Pack { config: Config, pack: SoundPack },
    Volume(Config),
    Output(Config),
}
impl PlaybackChange {
    pub fn config(&self) -> &Config {
        match self {
            Self::Pack { config, .. } | Self::Volume(config) | Self::Output(config) => config,
        }
    }
    pub fn into_pack(self) -> Option<SoundPack> {
        match self {
            Self::Pack { pack, .. } => Some(pack),
            Self::Volume(_) | Self::Output(_) => None,
        }
    }
}

pub enum Prepared {
    Playback(PlaybackChange),
    Outputs(crate::audio::OutputList),
}

pub enum Target {
    Settings,
    Outputs,
}

pub enum Completion {
    Ready(Prepared),
    /// The worker discards completed payloads after cancellation or expiry.
    /// A successful save may still apply on next start, never active playback.
    Cancelled(Target),
    Failed {
        target: Target,
        phase: Phase,
        error: anyhow::Error,
    },
}

struct Job {
    change: Change,
    deadline: Instant,
    ticket: Ticket,
}

pub struct Worker {
    jobs: Option<Sender<Job>>,
    completed: Receiver<Completion>,
    active: Option<Ticket>,
    worker: Option<JoinHandle<()>>,
    retired: Option<Sender<SoundPack>>,
    retiring: Arc<AtomicUsize>,
    availability: Receiver<()>,
}

const MAX_RETIRING: usize = 2;

struct Retired {
    pack: SoundPack,
    internal: HashMap<usize, usize>,
}
impl Retired {
    fn new(pack: SoundPack) -> Self {
        let mut internal = HashMap::new();
        for samples in pack.samples.values() {
            *internal.entry(Arc::as_ptr(samples) as usize).or_default() += 1;
        }
        Self { pack, internal }
    }
    fn ready(&self) -> bool {
        self.pack.samples.values().all(|samples| {
            Arc::strong_count(samples) <= self.internal[&(Arc::as_ptr(samples) as usize)]
        })
    }
}

impl Worker {
    pub fn spawn(paths: Paths) -> Result<Self> {
        let (jobs, receiver) = bounded::<Job>(1);
        let (sender, completed) = bounded(1);
        let (retired, mut retire_rx) = bounded(MAX_RETIRING);
        let retiring = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&retiring);
        let (available, availability) = bounded(1);
        let worker = thread::Builder::new()
            .name("klicky-packs".into())
            .spawn(move || {
                let store = ConfigStore::new(paths.clone());
                let mut old: Vec<Retired> = Vec::with_capacity(MAX_RETIRING);
                loop {
                    old.retain(|pack| {
                        if pack.ready() {
                            count.fetch_sub(1, Ordering::AcqRel);
                            let _ = available.try_send(());
                            false
                        } else { true }
                    });
                    let wait = if old.is_empty() { Duration::from_secs(3600) }
                        else { Duration::from_millis(100) };
                    let job = select_biased! {
                        recv(retire_rx) -> pack => {
                            match pack { Ok(pack) => old.push(Retired::new(pack)), Err(_) => retire_rx = never() }
                            continue;
                        },
                        recv(receiver) -> job => match job { Ok(job) => job, Err(_) => break },
                        default(wait) => continue,
                    };
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        prepare(&paths, &store, &job)
                    }))
                    .unwrap_or_else(|_| {
                        Err(anyhow::anyhow!(
                            "pack worker panicked; a persistence outcome may be unknown"
                        ))
                    });
                    let expired = job.ticket.is_cancelled() || Instant::now() >= job.deadline;
                    let phase = job.ticket.phase();
                    job.ticket.phase.store(2, Ordering::Release);
                    let target = if matches!(job.change, Change::Outputs) { Target::Outputs } else { Target::Settings };
                    let completion = match result {
                        Ok(prepared) if expired => {
                            drop(prepared); // Prepared PCM is freed on its worker.
                            Completion::Cancelled(target)
                        }
                        Ok(prepared) => Completion::Ready(prepared),
                        Err(error) => Completion::Failed { target, phase, error },
                    };
                    if sender.send(completion).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            jobs: Some(jobs),
            completed,
            active: None,
            worker: Some(worker),
            retired: Some(retired),
            retiring,
            availability,
        })
    }

    pub fn submit(&mut self, change: Change, deadline: Instant) -> Result<Ticket> {
        if self.is_busy() {
            bail!("another configuration transaction is in progress");
        }
        if Instant::now() >= deadline {
            bail!("configuration transaction deadline expired");
        }
        let ticket = Ticket::new();
        self.jobs
            .as_ref()
            .context("pack worker is stopping")?
            .try_send(Job {
                change,
                deadline,
                ticket: ticket.clone(),
            })
            .map_err(|_| anyhow::anyhow!("pack worker is unavailable"))?;
        self.active = Some(ticket.clone());
        Ok(ticket)
    }

    /// Use for readiness selection; consume through finish() to release the slot.
    pub fn completed(&self) -> &Receiver<Completion> {
        &self.completed
    }

    pub fn finish(&mut self) -> Option<Completion> {
        let result = self.completed.try_recv().ok()?;
        self.active = None;
        Some(result)
    }

    pub fn is_busy(&self) -> bool {
        self.active.is_some() || self.retiring.load(Ordering::Acquire) >= MAX_RETIRING
    }

    pub fn availability(&self) -> &Receiver<()> {
        &self.availability
    }

    /// Invalidate old voices before retiring. Keep audio alive until its sources
    /// release their Arcs, and close audio before stopping this worker.
    pub fn retire(&self, pack: SoundPack) -> std::result::Result<(), SoundPack> {
        if self
            .retiring
            .fetch_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count < MAX_RETIRING).then_some(count + 1)
            })
            .is_err()
        {
            return Err(pack);
        }
        let result = match &self.retired {
            Some(sender) => sender.try_send(pack).map_err(|error| error.into_inner()),
            None => Err(pack),
        };
        if result.is_err() {
            self.retiring.fetch_sub(1, Ordering::AcqRel);
        }
        result
    }

    pub fn has_exited(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn request_stop(&mut self) {
        if let Some(ticket) = &self.active {
            ticket.cancel();
        }
        self.jobs.take();
        self.retired.take();
    }

    /// Keep the host's instance lease until this confirms exit. A blocked OS read
    /// or save cannot be made safe by terminating a thread or freeing its buffers.
    pub fn shutdown(&mut self, deadline: Instant) -> Result<()> {
        self.request_stop();
        let Some(worker) = self.worker.as_ref() else {
            return Ok(());
        };
        loop {
            match unsafe {
                WaitForSingleObject(
                    HANDLE(worker.as_raw_handle()),
                    super::pipe::io::wait_milliseconds(deadline),
                )
            } {
                WAIT_OBJECT_0 => break,
                WAIT_TIMEOUT if Instant::now() >= deadline => {
                    bail!("pack worker shutdown timed out")
                }
                WAIT_TIMEOUT => (),
                WAIT_FAILED => return Err(::windows::core::Error::from_thread().into()),
                _ => bail!("unexpected pack worker wait result"),
            }
        }
        self.worker
            .take()
            .expect("observed pack worker")
            .join()
            .map_err(|_| anyhow::anyhow!("pack worker panicked"))?;
        Ok(())
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.request_stop();
    }
}

fn prepare(paths: &Paths, store: &ConfigStore, job: &Job) -> Result<Prepared> {
    let cancelled =
        || job.ticket.cancelled.load(Ordering::Acquire) || Instant::now() >= job.deadline;
    let check = || -> Result<()> {
        if cancelled() {
            bail!("configuration transaction cancelled or expired");
        }
        Ok(())
    };
    check()?;
    let persist = |patch: &mut dyn FnMut(&mut Config) -> Result<()>| -> Result<Config> {
        check()?;
        job.ticket.phase.store(1, Ordering::Release);
        store.update(|config| {
            check()?;
            patch(config)
        })
    };
    match &job.change {
        Change::Bootstrap => {
            let mut config = store.load()?;
            check()?;
            let mut fallback = false;
            if paths.resolve_sound_pack(&config.sound_pack)?.is_none() {
                config.sound_pack = paths
                    .available_sound_packs()?
                    .into_iter()
                    .next()
                    .context("no sound packs found")?;
                fallback = true;
            }
            let directory = paths
                .resolve_sound_pack(&config.sound_pack)?
                .context("selected sound pack disappeared")?;
            let pack = SoundPack::load_bounded(&directory, &cancelled)?;
            if fallback {
                let name = config.sound_pack.clone();
                config = persist(&mut |config| {
                    config.sound_pack.clone_from(&name);
                    Ok(())
                })?;
            }
            Ok(Prepared::Playback(PlaybackChange::Pack { config, pack }))
        }
        Change::Switch(name) => {
            let directory = paths
                .resolve_sound_pack(name)?
                .with_context(|| missing_sound_pack_message(name))?;
            let pack = SoundPack::load_bounded(&directory, &cancelled)?;
            let config = persist(&mut |config| {
                config.sound_pack.clone_from(name);
                Ok(())
            })?;
            Ok(Prepared::Playback(PlaybackChange::Pack { config, pack }))
        }
        Change::Outputs => {
            let outputs = super::audio::devices::enumerate()?;
            check()?;
            Ok(Prepared::Outputs(outputs))
        }
        Change::Output(preference) => {
            super::audio::devices::validate_selection(preference)?;
            check()?;
            let config = persist(&mut |config| {
                config.audio_output = preference.clone();
                Ok(())
            })?;
            Ok(Prepared::Playback(PlaybackChange::Output(config)))
        }
        Change::Volume(level) => {
            let config = persist(&mut |config| {
                config.volume = *level;
                Ok(())
            })?;
            Ok(Prepared::Playback(PlaybackChange::Volume(config)))
        }
    }
}
fn missing_sound_pack_message(name: &str) -> String {
    const MAX_BYTES: usize = 512;
    const MAX_CHARS: usize = 180;
    const ELLIPSIS: &str = "...";

    let prefix = "Sound pack '";
    let suffix = "' not found. Run 'klicky list' to see available sound packs.";

    let full_message = format!("{prefix}{name}{suffix}");

    if full_message.len() <= MAX_BYTES && full_message.chars().count() <= MAX_CHARS {
        return full_message;
    }

    let max_name_bytes = MAX_BYTES - prefix.len() - suffix.len() - ELLIPSIS.len();
    let max_name_chars =
        MAX_CHARS - prefix.chars().count() - suffix.chars().count() - ELLIPSIS.chars().count();

    let mut end = 0;
    for (chars, (index, ch)) in name.char_indices().enumerate() {
        if chars >= max_name_chars || index + ch.len_utf8() > max_name_bytes {
            break;
        }

        end = index + ch.len_utf8();
    }

    format!("{prefix}{}{ELLIPSIS}{suffix}", &name[..end])
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switch_prepares_before_saving_and_returns_only_persisted_changes() -> Result<()> {
        let root = crate::windows::TestRoot::new();
        let paths = root.paths();
        let store = ConfigStore::new(paths.clone());
        let dir = paths.user_sounds_dir().join("candidate");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("config.json"), r#"{"defines":{"A":[0,10]}}"#)?;
        let job = || Job {
            change: Change::Switch("candidate".into()),
            deadline: Instant::now() + Duration::from_secs(60),
            ticket: Ticket::new(),
        };
        let bad_pack = job();
        assert!(prepare(&paths, &store, &bad_pack).is_err());
        assert_eq!(bad_pack.ticket.phase(), Phase::Preparing);
        assert!(!paths.config_path().try_exists()?);

        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("sounds/cherrymx-black-abs/sound.ogg");
        std::fs::copy(source, dir.join("sound.ogg"))?;
        std::fs::write(paths.config_path(), b"invalid = [")?;
        let bad_config = job();
        assert!(prepare(&paths, &store, &bad_config).is_err());
        assert_eq!(bad_config.ticket.phase(), Phase::Persisting);
        assert_eq!(std::fs::read(paths.config_path())?, b"invalid = [");

        std::fs::remove_file(paths.config_path())?;
        let Prepared::Playback(PlaybackChange::Pack { config, pack }) =
            prepare(&paths, &store, &job())?
        else {
            panic!("missing prepared pack")
        };
        assert_eq!(config.sound_pack, "candidate");
        assert_eq!(store.load()?.sound_pack, config.sound_pack);
        assert!(!pack.samples["A"].is_empty());
        Ok(())
    }

    #[test]
    fn missing_pack_error_includes_actionable_hint() {
        let message = missing_sound_pack_message("missing-pack");

        assert!(message.contains("missing-pack"));
        assert!(message.contains("Run 'klicky list'"));
    }

    #[test]
    fn missing_pack_error_stays_within_ipc_limit() {
        let message = missing_sound_pack_message(&"a".repeat(1000));

        assert!(message.len() <= 512);
        assert!(message.chars().count() <= 180);
        assert!(message.ends_with("' not found. Run 'klicky list' to see available sound packs."));
    }

    #[test]
    fn missing_pack_error_handles_multibyte_names() {
        for name in ["界".repeat(500), "\u{1f3b9}".repeat(500)] {
            let message = missing_sound_pack_message(&name);
            assert!(message.len() <= 512);
            assert!(message.chars().count() <= 180);
            assert!(
                message.ends_with("' not found. Run 'klicky list' to see available sound packs.")
            );
        }
    }
}
