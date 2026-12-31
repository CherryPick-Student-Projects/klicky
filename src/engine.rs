mod benchmark;
mod settings;
use std::sync::{mpsc, Arc};
use std::thread;

use anyhow::{bail, Context, Result};
use benchmark::LatencyStats;

#[cfg(target_os = "linux")]
use crate::linux_audio as audio_backend;
#[cfg(target_os = "macos")]
use crate::macos_audio as audio_backend;
#[cfg(target_os = "macos")]
use crate::media_keys;
use crate::playback::{is_function_key, key_playback_volume};
use crate::{config, ipc, lifecycle, listener, soundpack};

/// Run the foreground sound engine under exclusive instance ownership.
///
/// Loads the saved configuration and returns when stopped or initialization fails.
pub fn run(benchmark: bool) -> Result<()> {
    let directory = config::ensure_runtime_dir()?;
    let _owner = match lifecycle::Owner::acquire(&directory)? {
        Some(owner) => owner,
        None => {
            if lifecycle::responsive(&directory) {
                println!("klicky is already running");
                return Ok(());
            }
            bail!("klicky is starting, stopping, or unresponsive; retry after it has stopped");
        }
    };

    let mut cfg = config::Config::load()?;
    let sound_roots = config::sound_roots();
    if config::resolve_sound_pack(&cfg.sound_pack, &sound_roots).is_none() {
        eprintln!(
            "Sound pack '{}' not found, trying first available...",
            cfg.sound_pack
        );
        let first = config::available_sound_packs(&sound_roots)?
            .into_iter()
            .next()
            .context("No sound packs found")?;
        cfg.sound_pack = first;
        cfg.save()?;
    }

    // The daemon owns the lifecycle lock, so only it initializes missing settings.
    cfg.initialize_if_missing()?;

    run_daemon(cfg, benchmark)
}

// Drop audio, then the active handle, before joining the PCM-owning worker.
struct Resources {
    player: audio_backend::Player,
    pack: Arc<soundpack::SoundPack>,
    settings: settings::Worker,
    #[cfg(target_os = "macos")]
    media_keys: Option<media_keys::Listener>,
}
impl Drop for Resources {
    fn drop(&mut self) {
        self.settings.cancel();
        #[cfg(target_os = "macos")]
        if let Some(listener) = &self.media_keys {
            listener.request_stop();
        }
        self.player.stop();
    }
}

fn run_daemon(mut cfg: config::Config, benchmark: bool) -> Result<()> {
    let sound_roots = config::sound_roots();

    let pack_path = config::resolve_sound_pack(&cfg.sound_pack, &sound_roots)
        .with_context(|| format!("Sound pack '{}' not found", cfg.sound_pack))?;
    let pack = Arc::new(soundpack::SoundPack::load_for_playback(
        &pack_path,
        &|| false,
    )?);
    let mut resources = Resources {
        player: audio_backend::Player::with_config(&cfg)?,
        settings: settings::Worker::spawn(sound_roots, Arc::clone(&pack))?,
        pack,
        #[cfg(target_os = "macos")]
        media_keys: None,
    };
    resources.player.set_volume(cfg.volume);

    let (ipc_tx, ipc_rx) = mpsc::sync_channel(8);
    ipc::start_server(ipc_tx)?;

    let (key_tx, key_rx) = mpsc::sync_channel(256);
    let (listener_error_tx, listener_error_rx) = mpsc::channel();
    #[cfg(target_os = "macos")]
    let media_key_tx = key_tx.clone();
    thread::spawn(move || {
        if let Err(error) = listener::start_listening(key_tx) {
            let _ = listener_error_tx.send(error);
        }
    });

    #[cfg(target_os = "macos")]
    {
        resources.media_keys = match media_keys::Listener::spawn(media_key_tx) {
            Ok(listener) => Some(listener),
            Err(error) => {
                eprintln!("Cannot start supplementary media-key worker: {error}; ordinary-key playback continues");
                None
            }
        };
    }

    let mut latencies = LatencyStats::default();

    println!(
        "klicky started with '{}' (volume: {})",
        cfg.sound_pack, cfg.volume
    );

    let mut playback = PlaybackControl::default();
    let mut audio_pending: Option<(Option<ipc::Request>, audio_backend::PendingReply)> = None;

    loop {
        expire_snooze(&mut resources.player, &mut playback)?;
        resources.settings.poll(
            &mut cfg,
            &mut resources.pack,
            &mut resources.player,
            &mut playback,
        )?;
        refresh_audio(&mut resources.player, &mut playback);
        if let Some((request, response)) = &mut audio_pending {
            match response.try_recv() {
                Ok(result) => {
                    refresh_audio(&mut resources.player, &mut playback);
                    let (request, _) = audio_pending.take().expect("pending audio request");
                    let response = match result {
                        Ok(audio_backend::Reply::Outputs(list)) => {
                            request.map(|mut request| request.outputs(list))
                        }
                        Ok(audio_backend::Reply::Changed(next)) => {
                            cfg = next;
                            request.map(|mut request| {
                                request.audio(resources.player.status(playback.paused()))
                            })
                        }
                        Ok(audio_backend::Reply::Retrying) => request.map(|mut request| {
                            request.audio(resources.player.status(playback.paused()))
                        }),
                        Err(error) => request.map(|mut request| request.reject(error)),
                    };
                    if let Some(Err(error)) = response {
                        eprintln!("Failed to respond to audio request: {error:#}");
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    let (request, _) = audio_pending.take().expect("pending audio request");
                    if let Some(mut request) = request {
                        let _ = request.reject("Audio worker stopped");
                    }
                }
                Err(mpsc::TryRecvError::Empty) if request.is_some() && response.expired() => {
                    let cancelled = response.cancel();
                    let mut request = request.take().expect("pending IPC request");
                    if cancelled {
                        audio_pending = None;
                        let _ = request.reject("Audio request timed out");
                    } else {
                        // A settings write already started. Bound the IPC wait,
                        // but serialize writes until the worker reports its result.
                        let _ = request.reject(
                            "Audio request timed out while applying settings; check status",
                        );
                    }
                }
                Err(mpsc::TryRecvError::Empty) => (),
            }
        }
        if let Ok(error) = listener_error_rx.try_recv() {
            return Err(error.context("key listener stopped"));
        }
        for mut request in ipc_rx.try_iter().take(8) {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if (audio_pending.is_some() || resources.settings.busy())
                && matches!(
                    request.command,
                    ipc::Command::Switch { .. }
                        | ipc::Command::Volume { .. }
                        | ipc::Command::Audio {
                            command: crate::audio::AudioCommand::Outputs
                                | crate::audio::AudioCommand::Select { .. }
                                | crate::audio::AudioCommand::FollowDefault
                                | crate::audio::AudioCommand::Retry
                        }
                )
            {
                let _ = request
                    .reject("settings change is still in progress; retry after it completes");
                continue;
            }
            match request.command.clone() {
                ipc::Command::Stop => {
                    resources.settings.cancel();
                    if let Some((_, response)) = &audio_pending {
                        response.cancel();
                    }
                    resources.player.stop();
                    let _ = request.acknowledge();
                    if benchmark {
                        print_latency_summary(&latencies.samples);
                    }
                    return Ok(());
                }
                ipc::Command::Switch { .. } | ipc::Command::Volume { .. } => {
                    resources.settings.submit(request, &cfg)?;
                }
                ipc::Command::Pause | ipc::Command::Resume => {
                    resources.player.clear();
                    playback.set_paused(matches!(request.command, ipc::Command::Pause));
                    let _ = request.acknowledge();
                }
                ipc::Command::Quiet { command } => {
                    let now = crate::quiet::clock::now()?;
                    if playback.quiet.expire_snooze(now) {
                        resources.player.clear();
                        playback.accept_events_since = std::time::Instant::now();
                    }
                    match playback.quiet.apply(&command, now) {
                        Ok(changed) => {
                            if changed {
                                resources.player.clear();
                                playback.accept_events_since = std::time::Instant::now();
                            }
                            let _ = request.quiet(playback.quiet.status(now));
                        }
                        Err(error) => {
                            let _ = request.reject(error.to_string());
                        }
                    }
                }
                ipc::Command::PlaybackStatus => {
                    let _ = request.playback(ipc::PlaybackState {
                        sound_pack: cfg.sound_pack.clone(),
                        volume: cfg.volume,
                        paused: playback.paused(),
                    });
                }
                ipc::Command::Audio { command } => {
                    if command == crate::audio::AudioCommand::Status {
                        refresh_audio(&mut resources.player, &mut playback);
                        let _ = request.audio(resources.player.status(playback.paused()));
                    } else {
                        match resources.player.submit(command, &cfg) {
                            Ok(response) => audio_pending = Some((Some(request), response)),
                            Err(error) => {
                                let _ = request.reject(format!("{error:#}"));
                            }
                        }
                    }
                }
                ipc::Command::Status => {
                    let _ = request.acknowledge();
                }
            }
        }

        expire_snooze(&mut resources.player, &mut playback)?;
        for key_event in key_rx.try_iter().take(64) {
            if !playback.accepts(key_event.timestamp) {
                continue;
            }
            let pack = &resources.pack;
            let Some(samples) = pack.samples.get(key_event.key_name) else {
                continue;
            };
            if is_function_key(key_event.key_name) {
                resources.player.play_with_volume(
                    samples,
                    pack.channels,
                    pack.sample_rate,
                    key_playback_volume(cfg.volume, key_event.key_name),
                );
            } else {
                resources
                    .player
                    .play(samples, pack.channels, pack.sample_rate);
            }

            if benchmark {
                let latency_us = key_event.timestamp.elapsed().as_micros() as f64;
                let latency_ms = latency_us / 1000.0;
                latencies.record(latency_ms);
                eprintln!(
                    "[{}] {:.2}ms  (avg: {:.2}ms, min: {:.2}ms, max: {:.2}ms, n={})",
                    key_event.key_name,
                    latency_ms,
                    latencies.average(),
                    latencies.min,
                    latencies.max,
                    latencies.samples.len(),
                );
            }
        }

        thread::sleep(std::time::Duration::from_micros(500));
    }
}

fn refresh_audio(player: &mut audio_backend::Player, playback: &mut PlaybackControl) {
    if player.poll() {
        playback.accept_events_since = std::time::Instant::now();
    }
}

struct PlaybackControl {
    quiet: crate::quiet::QuietState,
    accept_events_since: std::time::Instant,
}

impl Default for PlaybackControl {
    fn default() -> Self {
        Self {
            quiet: crate::quiet::QuietState::default(),
            accept_events_since: std::time::Instant::now(),
        }
    }
}

impl PlaybackControl {
    fn set_paused(&mut self, paused: bool) {
        self.quiet.set_manual_paused(paused);
        self.accept_events_since = std::time::Instant::now();
    }

    fn accepts(&self, timestamp: std::time::Instant) -> bool {
        !self.quiet.reasons().is_quiet() && timestamp >= self.accept_events_since
    }

    fn paused(&self) -> bool {
        self.quiet.reasons().manual_paused
    }
}

fn expire_snooze(player: &mut audio_backend::Player, playback: &mut PlaybackControl) -> Result<()> {
    // Do not query the native clock when there is no timer to expire.
    if playback.quiet.reasons().snoozed && playback.quiet.expire_snooze(crate::quiet::clock::now()?)
    {
        player.clear();
        playback.accept_events_since = std::time::Instant::now();
    }
    Ok(())
}

fn latency_percentiles(latencies: &[f64]) -> Option<(f64, f64, f64)> {
    let n = latencies.len();
    if n == 0 {
        return None;
    }
    let mut sorted = latencies.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = sorted[n / 2];
    let p95 = sorted[(n as f64 * 0.95) as usize];
    let p99 = sorted[(n as f64 * 0.99) as usize];
    Some((p50, p95, p99))
}

fn print_latency_summary(latencies: &[f64]) {
    let Some((p50, p95, p99)) = latency_percentiles(latencies) else {
        return;
    };
    let n = latencies.len();
    let avg = latencies.iter().sum::<f64>() / n as f64;
    let min = latencies.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = latencies.iter().cloned().fold(f64::NEG_INFINITY, f64::max);

    eprintln!("\n=== Latency Summary ({} keypresses) ===", n);
    eprintln!("  avg:  {:.2}ms", avg);
    eprintln!("  min:  {:.2}ms", min);
    eprintln!("  max:  {:.2}ms", max);
    eprintln!("  p50:  {:.2}ms", p50);
    eprintln!("  p95:  {:.2}ms", p95);
    eprintln!("  p99:  {:.2}ms", p99);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_request::RequestDeadline;
    use settings::{Change, Prepared};
    use std::path::PathBuf;

    #[test]
    fn latency_summary_skips_empty_history() {
        assert_eq!(latency_percentiles(&[]), None);
    }

    #[test]
    fn latency_summary_uses_zero_based_indices_without_interpolation() {
        let samples = [4.0, 1.0, 4.0, 2.0];
        assert_eq!(latency_percentiles(&samples), Some((4.0, 4.0, 4.0)));

        let reversed: Vec<f64> = (0..100).rev().map(f64::from).collect();
        assert_eq!(latency_percentiles(&reversed), Some((50.0, 95.0, 99.0)));
    }

    fn switch_pack(
        config: &mut config::Config,
        pack: &mut Arc<soundpack::SoundPack>,
        name: &str,
        roots: &[PathBuf],
        persist: impl FnOnce(&config::Config) -> Result<()>,
    ) -> Result<()> {
        let deadline =
            RequestDeadline::new(std::time::Instant::now() + std::time::Duration::from_secs(120));
        if let Prepared::Pack(next, next_pack) =
            settings::prepare(Change::Pack(name.into()), config, roots, &deadline, persist)?
        {
            *config = next;
            *pack = next_pack;
        }
        Ok(())
    }
    fn set_config_volume(
        config: &mut config::Config,
        level: f32,
        persist: impl FnOnce(&config::Config) -> Result<()>,
    ) -> Result<f32> {
        let deadline =
            RequestDeadline::new(std::time::Instant::now() + std::time::Duration::from_secs(120));
        if let Prepared::Volume(next) =
            settings::prepare(Change::Volume(level), config, &[], &deadline, persist)?
        {
            *config = next;
        }
        Ok(level)
    }

    #[test]
    fn pause_and_resume_discard_old_events_without_replaying_them() {
        let mut playback = PlaybackControl::default();
        assert!(playback.accepts(std::time::Instant::now()));
        playback.set_paused(true);
        let during_pause = std::time::Instant::now();
        assert!(!playback.accepts(during_pause));
        playback.set_paused(false);
        // Avoid depending on clock resolution at the transition boundary.
        assert!(!playback.accepts(during_pause - std::time::Duration::from_millis(1)));
        assert!(playback.accepts(std::time::Instant::now()));
    }

    #[test]
    fn key_playback_volume_keeps_zero_silent_for_all_key_categories() {
        for key_name in ["A", "NEXTSONG", "F1", "F12"] {
            assert_eq!(key_playback_volume(0.0, key_name), 0.0, "{key_name}");
        }
    }

    #[test]
    fn temporary_quiet_and_expiry_do_not_override_manual_pause_or_input_fences() {
        let mut playback = PlaybackControl::default();
        let before = std::time::Instant::now() - std::time::Duration::from_secs(1);
        playback
            .quiet
            .snooze(
                std::time::Duration::ZERO,
                crate::quiet::SnoozeDuration::from_minutes(1).unwrap(),
            )
            .unwrap();
        assert!(!playback.accepts(std::time::Instant::now()));
        playback.set_paused(true);
        assert!(playback
            .quiet
            .expire_snooze(std::time::Duration::from_secs(60)));
        assert!(!playback.accepts(std::time::Instant::now()));
        playback.set_paused(false);
        assert!(!playback.accepts(before));
        assert!(playback.accepts(std::time::Instant::now()));
        playback.quiet.set_microphone_quiet(true);
        playback.set_paused(false);
        assert!(!playback.accepts(std::time::Instant::now()));
    }

    #[test]
    fn function_key_boost_respects_volume_boundaries() {
        assert_eq!(key_playback_volume(0.25, "F1"), 0.45);
        assert_eq!(key_playback_volume(0.8, "F12"), 1.0);
        assert_eq!(key_playback_volume(1.0, "F1"), 1.0);
        assert_eq!(key_playback_volume(0.25, "A"), 0.25);
        assert_eq!(key_playback_volume(0.25, "NEXTSONG"), 0.25);
    }

    #[cfg(feature = "pack-prototype")]
    #[test]
    fn daemon_rejects_empty_pack_before_starting_audio() -> Result<()> {
        let dir = soundpack::tests::PackFixture::new()?;
        std::fs::write(dir.0.join("config.json"), br#"{"defines":{}}"#)?;
        let cfg = config::Config {
            sound_pack: dir.0.to_str().unwrap().to_owned(),
            ..Default::default()
        };
        let error = run_daemon(cfg, false).unwrap_err();
        assert!(error.to_string().contains("between 1 and 512"), "{error:#}");
        Ok(())
    }

    #[cfg(feature = "pack-prototype")]
    #[test]
    fn rejected_pack_never_reaches_persistence_or_replaces_audio() -> Result<()> {
        let roots = [PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("sounds")];
        let mut config = config::Config::default();
        let original = config.sound_pack.clone();
        let mut pack = Arc::new(soundpack::SoundPack::load_for_playback(
            &roots[0].join(&original),
            &|| false,
        )?);
        let active = Arc::clone(&pack);
        let dir = soundpack::tests::PackFixture::new()?;
        std::fs::write(dir.0.join("config.json"), br#"{"defines":{}}"#)?;
        let name = dir.0.file_name().unwrap().to_str().unwrap();
        let error = switch_pack(
            &mut config,
            &mut pack,
            name,
            &[std::env::temp_dir()],
            |_| panic!("persisted rejected pack"),
        )
        .unwrap_err();
        assert!(error.to_string().contains("between 1 and 512"));
        assert_eq!(config.sound_pack, original);
        assert!(Arc::ptr_eq(&active, &pack));
        Ok(())
    }

    #[test]
    fn failed_switch_persistence_does_not_change_runtime_or_config() -> Result<()> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let roots = [manifest.join("sounds")];
        let mut config = config::Config {
            sound_pack: "eg-oreo".to_string(),
            volume: 0.5,
            audio_output: Default::default(),
            updates: Default::default(),
        };
        let mut pack = Arc::new(soundpack::SoundPack::load(&roots[0].join("eg-oreo"))?);
        let old_channels = pack.channels;
        let old_rate = pack.sample_rate;
        let old_keys = pack
            .samples
            .keys()
            .cloned()
            .collect::<std::collections::HashSet<_>>();

        let result = switch_pack(&mut config, &mut pack, "cherrymx-blue-abs", &roots, |_| {
            anyhow::bail!("simulated read-only config")
        });

        assert!(result.is_err());
        assert_eq!(config.sound_pack, "eg-oreo");
        assert_eq!(pack.channels, old_channels);
        assert_eq!(pack.sample_rate, old_rate);
        assert_eq!(
            pack.samples
                .keys()
                .cloned()
                .collect::<std::collections::HashSet<_>>(),
            old_keys
        );
        Ok(())
    }

    #[test]
    fn successful_switch_persists_before_changing_runtime_state() -> Result<()> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let roots = [manifest.join("sounds")];
        let mut config = config::Config {
            sound_pack: "eg-oreo".to_string(),
            volume: 0.5,
            audio_output: Default::default(),
            updates: Default::default(),
        };
        let mut pack = Arc::new(soundpack::SoundPack::load(&roots[0].join("eg-oreo"))?);
        let mut persisted_name = None;

        switch_pack(
            &mut config,
            &mut pack,
            "cherrymx-blue-abs",
            &roots,
            |next| {
                persisted_name = Some(next.sound_pack.clone());
                Ok(())
            },
        )?;

        assert_eq!(persisted_name.as_deref(), Some("cherrymx-blue-abs"));
        assert_eq!(config.sound_pack, "cherrymx-blue-abs");
        Ok(())
    }

    #[test]
    fn failed_volume_persistence_does_not_change_config() {
        let mut config = config::Config {
            sound_pack: "eg-oreo".to_string(),
            volume: 0.5,
            audio_output: Default::default(),
            updates: Default::default(),
        };
        let result = set_config_volume(&mut config, 0.8, |_| {
            anyhow::bail!("simulated read-only config")
        });
        assert!(result.is_err());
        assert_eq!(config.volume, 0.5);
    }

    #[test]
    fn volume_update_validates_finite_range_and_persists_boundaries() -> Result<()> {
        for invalid in [-0.1, 1.1, f32::NAN, f32::INFINITY] {
            let mut config = config::Config::default();
            assert!(set_config_volume(&mut config, invalid, |_| Ok(())).is_err());
            assert_eq!(config.volume, 0.8);
        }
        for valid in [0.0, 0.5, 1.0] {
            let mut config = config::Config::default();
            let mut persisted = None;
            assert_eq!(
                set_config_volume(&mut config, valid, |next| {
                    persisted = Some(next.volume);
                    Ok(())
                })?,
                valid
            );
            assert_eq!(config.volume, valid);
            assert_eq!(persisted, Some(valid));
        }
        Ok(())
    }
}
