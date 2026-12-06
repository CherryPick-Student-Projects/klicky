//! Per-application desktop routing; no global device/profile changes.
mod pulse;
use crate::unix_audio::{invalidate, Heartbeat, Job, Shared, State};
pub(crate) use crate::unix_audio::{PendingReply, Player, Reply};
pub(crate) const NAME: &str = "Linux audio";
pub(crate) const THREAD_NAME: &str = "klicky-linux-audio";

use std::num::{NonZeroU16, NonZeroU32};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use rodio::mixer::Mixer;

use crate::audio::{
    AudioCommand, Availability, Backend, OutputDevice, OutputList, OutputPreference,
};

const HEALTH: Duration = Duration::from_millis(250);
const RETRY: Duration = Duration::from_secs(1);

pub(crate) fn validate_preference(preference: &OutputPreference) -> Result<()> {
    preference.validate()?;
    if matches!(preference, OutputPreference::Device { backend, .. } if *backend != Backend::PulseAudio)
    {
        bail!("desktop Linux selection requires pulse-audio sink IDs, including on PipeWire; ALSA-only playback supports system default");
    }
    Ok(())
}

pub(crate) fn outputs() -> Result<OutputList> {
    pulse::Connection::connect()?.outputs()
}

pub(crate) fn validate_selection(command: &AudioCommand) -> Result<Option<OutputPreference>> {
    let preference = match command {
        AudioCommand::Select { backend, id } => OutputPreference::Device {
            backend: *backend,
            id: id.clone(),
        },
        AudioCommand::FollowDefault => OutputPreference::SystemDefault,
        _ => return Ok(None),
    };
    validate_preference(&preference)?;
    if !preference.is_default() {
        pulse::Connection::connect()?.resolve(&preference)?;
    }
    Ok(Some(preference))
}

enum Output {
    Desktop(pulse::Output),
    Alsa(crate::player::Player),
}
struct Playing {
    output: Output,
    heartbeat: Option<Arc<AtomicU64>>,
    last_tick: u64,
    pulse_at: Instant,
    announced: bool,
}
impl Playing {
    fn mixer_format(&self) -> (Mixer, NonZeroU16, NonZeroU32) {
        match &self.output {
            Output::Desktop(output) => (output.mixer.clone(), output.channels, output.rate),
            Output::Alsa(player) => player.output(),
        }
    }
    fn device(&self) -> Option<OutputDevice> {
        match &self.output {
            Output::Desktop(output) => Some(output.device.clone()),
            Output::Alsa(_) => None,
        }
    }
}

#[derive(Default)]
struct Host {
    desktop: Option<pulse::Connection>,
    connected_once: bool,
    stale: bool,
    last_probe: Option<Instant>,
}
impl Host {
    fn desktop(&mut self) -> Result<&mut pulse::Connection> {
        if self.desktop.is_none() {
            self.desktop = Some(pulse::Connection::connect()?);
            self.connected_once = true;
            self.stale = false;
            self.last_probe = Some(Instant::now());
        }
        let connection = self.desktop.as_mut().unwrap();
        if self.stale || !connection.alive() {
            bail!("desktop audio server is reconnecting");
        }
        Ok(connection)
    }
    fn open(&mut self, preference: &OutputPreference) -> Result<Playing> {
        let output = match self.desktop() {
            Ok(connection) => {
                let device = connection.resolve(preference)?;
                Output::Desktop(connection.open(device)?)
            }
            Err(error) => {
                let local_absent = error
                    .chain()
                    .filter_map(|cause| cause.downcast_ref::<pulse::Error>())
                    .any(pulse::Error::is_absent);
                if self.connected_once
                    || !preference.is_default()
                    || std::env::var_os("PULSE_SERVER").is_some()
                    || !local_absent
                {
                    return Err(error);
                }
                Output::Alsa(crate::player::Player::new()?)
            }
        };
        let heartbeat = if matches!(output, Output::Alsa(_)) {
            Some(Arc::new(AtomicU64::new(0)))
        } else {
            None
        };
        let playing = Playing {
            output,
            heartbeat: heartbeat.clone(),
            last_tick: 0,
            pulse_at: Instant::now(),
            announced: false,
        };
        let (mixer, channels, rate) = playing.mixer_format();
        if let Some(heartbeat) = heartbeat {
            mixer.add(Heartbeat {
                ticks: heartbeat,
                channels,
                rate,
                until_tick: 0,
            });
        }
        Ok(playing)
    }
    fn prepare(&mut self, job: &Job) -> Result<Reply> {
        anyhow::ensure!(!job.deadline.expired(), "Audio request expired");
        match &job.command {
            AudioCommand::Outputs => Ok(Reply::Outputs(self.desktop()?.outputs()?)),
            AudioCommand::Retry => {
                job.deadline.begin_commit()?;
                Ok(Reply::Retrying)
            }
            command => {
                let preference = match command {
                    AudioCommand::Select { backend, id } => OutputPreference::Device {
                        backend: *backend,
                        id: id.clone(),
                    },
                    AudioCommand::FollowDefault => OutputPreference::SystemDefault,
                    _ => bail!("unexpected Linux audio request"),
                };
                validate_preference(&preference)?;
                if !preference.is_default() {
                    self.desktop()?.resolve(&preference)?;
                }
                job.deadline.commit(|| {
                    let mut next = job.config.clone();
                    next.audio_output = preference;
                    next.save()?;
                    Ok(Reply::Changed(next))
                })
            }
        }
    }
    fn healthy(&mut self, current: &mut Playing, preference: &OutputPreference) -> bool {
        if let Some(heartbeat) = &current.heartbeat {
            let tick = heartbeat.load(Ordering::Relaxed);
            if tick != current.last_tick {
                current.last_tick = tick;
                current.pulse_at = Instant::now();
            }
            if current.pulse_at.elapsed() >= RETRY {
                eprintln!("[klicky] ALSA audio renderer heartbeat stopped");
                return false;
            }
        }
        match &mut current.output {
            Output::Alsa(_) => true,
            Output::Desktop(output) => {
                let Some(connection) = &self.desktop else {
                    return false;
                };
                if !connection.alive() || !output.healthy() {
                    return false;
                }
                if self.last_probe.is_none_or(|last| last.elapsed() >= RETRY) {
                    if !connection.responsive() {
                        self.stale = true;
                        eprintln!("[klicky] desktop audio server did not answer its health query");
                        return false;
                    }
                    self.last_probe = Some(Instant::now());
                }
                if connection.dirty.swap(false, Ordering::AcqRel) {
                    return connection
                        .resolve(preference)
                        .is_ok_and(|device| device.output.id == output.device.id);
                }
                true
            }
        }
    }
}

pub(crate) fn run(shared: &Shared, jobs: Receiver<Job>, mut state: State) {
    let mut host = Host::default();
    let mut playing: Option<Playing> = None;
    let mut retry_at = Instant::now();
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let wait = if playing.as_ref().is_some_and(|stream| !stream.announced) {
            Duration::from_millis(10)
        } else if playing.is_some() {
            HEALTH
        } else {
            retry_at
                .saturating_duration_since(Instant::now())
                .min(HEALTH)
        };
        match jobs.recv_timeout(wait) {
            Ok(job) => {
                let result = host.prepare(&job);
                let reopen = match &result {
                    Ok(Reply::Changed(config)) => {
                        let changed = state.preference != config.audio_output;
                        state.preference = config.audio_output.clone();
                        changed
                    }
                    Ok(Reply::Retrying) => true,
                    _ => false,
                };
                if reopen {
                    invalidate(shared, &mut state);
                }
                let _ = job
                    .reply
                    .try_send(result.map_err(|error| format!("{error:#}")));
                if reopen {
                    playing.take();
                    retry_at = Instant::now();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => (),
        }
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        if playing
            .as_mut()
            .is_some_and(|stream| !host.healthy(stream, &state.preference))
        {
            invalidate(shared, &mut state);
            playing.take();
            retry_at = Instant::now() + RETRY;
        }
        if host.stale
            || host
                .desktop
                .as_ref()
                .is_some_and(|connection| !connection.alive())
        {
            // Drop the stream before disconnecting its context/mainloop.
            if playing.is_some() {
                invalidate(shared, &mut state);
                playing.take();
            }
            host.desktop.take();
        }
        if let Some(stream) = playing.as_mut() {
            if !stream.announced && (stream.heartbeat.is_none() || stream.last_tick != 0) {
                state.active = stream.device();
                state.mixer = Some(stream.mixer_format().0);
                state.selectable =
                    host.connected_once || matches!(stream.output, Output::Desktop(_));
                state.availability = Availability::Available;
                shared.publish(&state);
                stream.announced = true;
            }
        } else if Instant::now() >= retry_at {
            match host.open(&state.preference) {
                Ok(stream) => playing = Some(stream),
                Err(error) => {
                    if state.availability != Availability::Unavailable {
                        eprintln!("[klicky] audio unavailable: {error:#}");
                    }
                    state.availability = Availability::Unavailable;
                    shared.publish(&state);
                    retry_at = Instant::now() + RETRY;
                }
            }
        }
        // Capabilities belong to the connected adapter, not stream availability.
        // A failed default stream must not hide other selectable desktop sinks.
        if host.connected_once && !state.selectable {
            state.selectable = true;
            shared.publish(&state);
        }
    }
    invalidate(shared, &mut state);
    drop(playing);
    drop(host);
}
