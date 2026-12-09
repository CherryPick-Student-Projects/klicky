//! Core Audio ownership stays on one worker; input dispatch only uses a mixer.
mod devices;
use crate::unix_audio::{invalidate, Heartbeat, Job, Shared, State};
pub(crate) use crate::unix_audio::{PendingReply, Player, Reply};
pub(crate) fn validate_preference(preference: &OutputPreference) -> Result<()> {
    devices::validate(preference)
}
pub(crate) const NAME: &str = "Core Audio";
pub(crate) const THREAD_NAME: &str = "klicky-core-audio";

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use cpal_native::traits::DeviceTrait;
use cpal_native::{BufferSize, Device, SampleFormat};

use crate::audio::{AudioCommand, Availability, OutputDevice, OutputPreference};
use crate::native_sink::Sink;

pub(crate) use devices::outputs;

const HEALTH: Duration = Duration::from_millis(250);
const RETRY: Duration = Duration::from_secs(1);

pub(crate) fn validate_selection(command: &AudioCommand) -> Result<Option<OutputPreference>> {
    let preference = match command {
        AudioCommand::Select { backend, id } => OutputPreference::Device {
            backend: *backend,
            id: id.clone(),
        },
        AudioCommand::FollowDefault => OutputPreference::SystemDefault,
        _ => return Ok(None),
    };
    devices::validate(&preference)?;
    if !preference.is_default() {
        devices::resolve(&preference)?;
    }
    Ok(Some(preference))
}

struct Stream {
    sink: Sink,
    device: Device,
    output: OutputDevice,
    format: (u16, u32, SampleFormat),
    failed: Arc<AtomicBool>,
    heartbeat: Arc<AtomicU64>,
    last_tick: u64,
    pulse_at: Instant,
    announced: bool,
}
fn open(preference: &OutputPreference) -> Result<Stream> {
    let (device, output) = devices::resolve(preference)?;
    let config = device.default_output_config()?;
    let format = (
        config.channels(),
        config.sample_rate(),
        config.sample_format(),
    );
    let failed = Arc::new(AtomicBool::new(false));
    let mut error = None;
    for buffer in crate::player::BUFFER_SIZES
        .into_iter()
        .map(BufferSize::Fixed)
        .chain(Some(BufferSize::Default))
    {
        let errors = Arc::clone(&failed);
        match Sink::open(&device, buffer, move |error| {
            // A Core Audio processor-overload notification leaves the stream
            // running. Heartbeat supervision still catches an actual stall.
            if error.kind() != cpal_native::ErrorKind::Xrun {
                errors.store(true, Ordering::Release);
            }
        }) {
            Ok(sink) => {
                eprintln!("[klicky] audio output: {}", sink.description());
                let heartbeat = Arc::new(AtomicU64::new(0));
                sink.mixer().add(Heartbeat {
                    ticks: Arc::clone(&heartbeat),
                    channels: sink.channel_count(),
                    rate: sink.sample_rate(),
                    until_tick: 0,
                });
                return Ok(Stream {
                    sink,
                    device,
                    output,
                    format,
                    failed,
                    heartbeat,
                    last_tick: 0,
                    pulse_at: Instant::now(),
                    announced: false,
                });
            }
            Err(cause) => error = Some(cause),
        }
    }
    Err(error.context("no Core Audio stream configuration tried")?)
}

fn prepare(job: &Job) -> Result<Reply> {
    anyhow::ensure!(!job.deadline.expired(), "Core Audio request expired");
    match &job.command {
        AudioCommand::Outputs => Ok(Reply::Outputs(outputs()?)),
        AudioCommand::Retry => {
            job.deadline.begin_commit()?;
            Ok(Reply::Retrying)
        }
        command => {
            let preference = validate_selection(command)?.context("unexpected audio request")?;
            // A late native result must never overwrite newer settings. After
            // claiming the commit, there are no more native calls before the reply.
            job.deadline.commit(|| {
                let mut next = job.config.clone();
                next.audio_output = preference;
                next.save()?;
                Ok(Reply::Changed(next))
            })
        }
    }
}

pub(crate) fn run(shared: &Shared, jobs: Receiver<Job>, mut state: State) {
    let mut stream: Option<Stream> = None;
    let mut retry_at = Instant::now();
    loop {
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        match jobs.recv_timeout(if stream.is_some() {
            HEALTH
        } else {
            retry_at
                .saturating_duration_since(Instant::now())
                .min(HEALTH)
        }) {
            Ok(job) => {
                let result = prepare(&job);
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
                    stream.take();
                    retry_at = Instant::now();
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => (),
        }
        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        let recovery_delay = stream.as_mut().and_then(|current| {
            let tick = current.heartbeat.load(Ordering::Relaxed);
            if tick != current.last_tick {
                current.last_tick = tick;
                current.pulse_at = Instant::now();
            }
            let config = current.device.default_output_config();
            let route_changed = state.preference.is_default()
                && devices::default_id().ok().as_ref() != Some(&current.output.id);
            let format_changed = config
                .map(|config| {
                    (
                        config.channels(),
                        config.sample_rate(),
                        config.sample_format(),
                    ) != current.format
                })
                .unwrap_or(true);
            if route_changed || format_changed {
                return Some(Duration::ZERO);
            }
            if current.failed.load(Ordering::Acquire) || current.pulse_at.elapsed() >= RETRY {
                return Some(RETRY);
            }
            if !current.announced && tick != 0 {
                state.active = Some(current.output.clone());
                state.mixer = Some(current.sink.mixer().clone());
                state.availability = Availability::Available;
                shared.publish(&state);
                current.announced = true;
            }
            None
        });
        if let Some(delay) = recovery_delay {
            invalidate(shared, &mut state);
            stream.take();
            retry_at = Instant::now() + delay;
        }
        if stream.is_none() && Instant::now() >= retry_at {
            match open(&state.preference) {
                Ok(opened) => stream = Some(opened),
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
    }
    invalidate(shared, &mut state);
}
