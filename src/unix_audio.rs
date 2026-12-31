//! Shared Unix dispatch client and prepared-PCM sources; native workers own recovery.
use crate::audio::{
    AudioCommand, AudioStatus, Availability, OutputDevice, OutputList, OutputPreference,
};
use crate::audio_request::RequestDeadline;
use crate::config::Config;
#[cfg(target_os = "linux")]
use crate::linux_audio as backend;
#[cfg(target_os = "macos")]
use crate::macos_audio as backend;
use crate::player::PcmSource;
use anyhow::{Context, Result};
use rodio::mixer::Mixer;
use rodio::Source;
use std::num::{NonZeroU16, NonZeroU32};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
const REQUEST_DEADLINE: Duration = Duration::from_secs(2);
#[derive(Clone)]
pub(crate) struct State {
    pub(crate) epoch: u64,
    pub(crate) preference: OutputPreference,
    pub(crate) active: Option<OutputDevice>,
    pub(crate) availability: Availability,
    pub(crate) mixer: Option<Mixer>,
    pub(crate) selectable: bool,
}
pub(crate) struct Shared {
    pub(crate) stop: AtomicBool,
    pub(crate) changed: AtomicBool,
    pub(crate) route_epoch: Arc<AtomicU64>,
    pub(crate) state: Mutex<State>,
}
impl Shared {
    pub(crate) fn publish(&self, state: &State) {
        if let Ok(mut latest) = self.state.lock() {
            *latest = state.clone();
            latest.epoch = self.route_epoch.load(Ordering::Acquire);
            self.changed.store(true, Ordering::Release);
        }
    }
}
pub(crate) enum Reply {
    Outputs(OutputList),
    Changed(Config),
    Retrying,
}
pub(crate) type PendingReply = crate::audio_request::PendingReply<Reply>;
pub(crate) struct Job {
    pub(crate) command: AudioCommand,
    pub(crate) config: Config,
    pub(crate) reply: SyncSender<std::result::Result<Reply, String>>,
    pub(crate) deadline: Arc<RequestDeadline>,
}

pub(crate) struct Player {
    shared: Arc<Shared>,
    voices: Arc<AtomicU64>,
    jobs: SyncSender<Job>,
    done: Receiver<()>,
    worker: Option<thread::JoinHandle<()>>,
    state: State,
    volume: f32,
}
impl Player {
    pub(crate) fn with_config(config: &Config) -> Result<Self> {
        backend::validate_preference(&config.audio_output)?;
        let state = State {
            epoch: 0,
            preference: config.audio_output.clone(),
            active: None,
            availability: Availability::Initializing,
            mixer: None,
            selectable: true,
        };
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            changed: AtomicBool::new(false),
            route_epoch: Arc::new(AtomicU64::new(0)),
            state: Mutex::new(state.clone()),
        });
        let (jobs, receive) = mpsc::sync_channel(1);
        let (finished, done) = mpsc::sync_channel(1);
        let owner = Arc::clone(&shared);
        let initial = state.clone();
        let worker = thread::Builder::new()
            .name(backend::THREAD_NAME.into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    backend::run(&owner, receive, initial)
                }));
                if result.is_err() {
                    owner.route_epoch.fetch_add(1, Ordering::AcqRel);
                    if let Ok(mut state) = owner.state.lock() {
                        state.active = None;
                        state.mixer = None;
                        state.availability = Availability::Unavailable;
                        owner.changed.store(true, Ordering::Release);
                    }
                    eprintln!("[klicky] {} worker stopped unexpectedly", backend::NAME);
                }
                let _ = finished.try_send(());
            })?;
        Ok(Self {
            shared,
            voices: Arc::new(AtomicU64::new(0)),
            jobs,
            done,
            worker: Some(worker),
            state,
            volume: config.volume,
        })
    }
    pub(crate) fn poll(&mut self) -> bool {
        if !self.shared.changed.swap(false, Ordering::AcqRel) {
            return false;
        }
        if let Ok(state) = self.shared.state.lock() {
            self.state = state.clone();
        }
        true
    }
    pub(crate) fn status(&self, paused: bool) -> AudioStatus {
        AudioStatus {
            schema_version: 1,
            requested: Some(self.state.preference.clone()),
            active: self.state.active.clone(),
            availability: self.state.availability,
            manual_paused: paused,
            can_select: self.state.selectable,
            can_enumerate: self.state.selectable,
            can_retry: true,
        }
    }
    pub(crate) fn submit(&self, command: AudioCommand, config: &Config) -> Result<PendingReply> {
        command.validate()?;
        let (reply, response) = mpsc::sync_channel(1);
        let deadline = Arc::new(RequestDeadline::new(Instant::now() + REQUEST_DEADLINE));
        self.jobs
            .try_send(Job {
                command,
                config: config.clone(),
                reply,
                deadline: Arc::clone(&deadline),
            })
            .with_context(|| format!("{} worker is busy or unavailable", backend::NAME))?;
        Ok(PendingReply::new(response, deadline))
    }
    pub fn play(&mut self, samples: &Arc<Vec<i16>>, channels: u16, rate: u32) {
        self.play_with_volume(samples, channels, rate, self.volume);
    }
    pub fn play_with_volume(
        &mut self,
        samples: &Arc<Vec<i16>>,
        channels: u16,
        rate: u32,
        volume: f32,
    ) {
        // Amplifying by zero still queues and mixes the entire sample.
        if volume <= 0.0 || !volume.is_finite() {
            return;
        }
        let Some(mixer) = &self.state.mixer else {
            return;
        };
        let Some(mut source) = PcmSource::new(samples, channels, rate) else {
            return;
        };
        source.cancel_with(
            Arc::clone(&self.voices),
            self.voices.load(Ordering::Acquire),
        );
        mixer.add(
            RouteSource {
                source,
                route_epoch: Arc::clone(&self.shared.route_epoch),
                expected: self.state.epoch,
                until_check: 0,
            }
            .amplify(volume),
        );
    }
    /// Signal shutdown and silence queued PCM without waiting for native work.
    pub(crate) fn stop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.route_epoch.fetch_add(1, Ordering::AcqRel);
        self.clear();
    }
    pub fn clear(&mut self) {
        self.voices.fetch_add(1, Ordering::AcqRel);
    }
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
        if self.done.recv_timeout(Duration::from_secs(3)).is_err() {
            eprintln!(
                "[klicky] {} shutdown did not finish before the deadline",
                backend::NAME
            );
        }
        // An in-progress settings commit or native call still owns this worker.
        // A timeout is a diagnostic, never permission to release the lifecycle lease.
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(crate) fn invalidate(shared: &Shared, state: &mut State) {
    shared.route_epoch.fetch_add(1, Ordering::AcqRel);
    state.active = None;
    state.mixer = None;
    state.availability = Availability::Recovering;
    shared.publish(state);
}
struct RouteSource {
    source: PcmSource,
    route_epoch: Arc<AtomicU64>,
    expected: u64,
    until_check: u8,
}
impl Iterator for RouteSource {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.until_check == 0 {
            if self.route_epoch.load(Ordering::Acquire) != self.expected {
                return None;
            }
            self.until_check = 127;
        } else {
            self.until_check -= 1;
        }
        self.source.next()
    }
}
impl Source for RouteSource {
    fn channels(&self) -> NonZeroU16 {
        self.source.channels()
    }
    fn sample_rate(&self) -> NonZeroU32 {
        self.source.sample_rate()
    }
    fn current_span_len(&self) -> Option<usize> {
        self.source.current_span_len()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.source.total_duration()
    }
}
pub(crate) struct Heartbeat {
    pub(crate) ticks: Arc<AtomicU64>,
    pub(crate) channels: NonZeroU16,
    pub(crate) rate: NonZeroU32,
    pub(crate) until_tick: u8,
}
impl Iterator for Heartbeat {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.until_tick == 0 {
            self.ticks.fetch_add(1, Ordering::Relaxed);
            self.until_tick = 127;
        } else {
            self.until_tick -= 1;
        }
        Some(0.0)
    }
}
impl Source for Heartbeat {
    fn channels(&self) -> NonZeroU16 {
        self.channels
    }
    fn sample_rate(&self) -> NonZeroU32 {
        self.rate
    }
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn muted_bursts_do_not_queue_pcm_or_interrupt_the_route() {
        let (mixer, mut output) =
            rodio::mixer::mixer(1.try_into().unwrap(), 44100.try_into().unwrap());
        let state = State {
            epoch: 0,
            preference: Default::default(),
            active: None,
            availability: Availability::Available,
            mixer: Some(mixer),
            selectable: true,
        };
        let (finished, done) = mpsc::sync_channel(1);
        finished.send(()).unwrap();
        let mut player = Player {
            shared: Arc::new(Shared {
                stop: AtomicBool::new(false),
                changed: AtomicBool::new(false),
                route_epoch: Arc::new(AtomicU64::new(0)),
                state: Mutex::new(state.clone()),
            }),
            voices: Arc::new(AtomicU64::new(0)),
            jobs: mpsc::sync_channel(1).0,
            done,
            worker: None,
            state,
            volume: 0.0,
        };
        let samples = Arc::new(vec![8192; 44100]);
        for _ in 0..128 {
            player.play(&samples, 1, 44100);
            player.play_with_volume(
                &samples,
                1,
                44100,
                crate::playback::key_playback_volume(0.0, "F1"),
            );
        }
        assert_eq!(Arc::strong_count(&samples), 1);
        assert_eq!(output.next(), None);

        player.set_volume(0.5);
        player.play(&samples, 1, 44100);
        assert!(output.next().unwrap() > 0.0);
        player.clear();
        assert_eq!(output.next(), None);
        assert_eq!(Arc::strong_count(&samples), 1);
    }
}
