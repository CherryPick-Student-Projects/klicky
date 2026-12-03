use std::sync::mpsc;
use std::thread;

use anyhow::{bail, Context, Result};

#[cfg(target_os = "macos")]
use crate::media_keys;
use crate::playback::{is_function_key, key_playback_volume};
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use crate::player;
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
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    cfg.audio_output.require_system_default()?;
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

    run_daemon(cfg, benchmark)?;

    Ok(())
}

fn run_daemon(mut cfg: config::Config, benchmark: bool) -> Result<()> {
    let sound_roots = config::sound_roots();

    // Load sound pack
    let pack_path = config::resolve_sound_pack(&cfg.sound_pack, &sound_roots)
        .with_context(|| format!("Sound pack '{}' not found", cfg.sound_pack))?;
    let mut pack = soundpack::SoundPack::load(&pack_path)?;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let mut player = player::Player::new()?;
    #[cfg(target_os = "linux")]
    let mut player = crate::linux_audio::Player::with_config(&cfg)?;
    #[cfg(target_os = "macos")]
    let mut player = crate::macos_audio::Player::with_config(&cfg)?;
    player.set_volume(cfg.volume);

    // IPC channel
    let (ipc_tx, ipc_rx) = mpsc::channel();
    ipc::start_server(ipc_tx)?;

    // Key listener channel
    let (key_tx, key_rx) = mpsc::channel();
    let (listener_error_tx, listener_error_rx) = mpsc::channel();
    #[cfg(target_os = "macos")]
    let media_key_tx = key_tx.clone();
    thread::spawn(move || {
        if let Err(error) = listener::start_listening(key_tx) {
            let _ = listener_error_tx.send(error);
        }
    });

    #[cfg(target_os = "macos")]
    media_keys::start_media_key_listener(media_key_tx);

    // Latency tracking
    let mut latencies: Vec<f64> = Vec::new();

    println!(
        "klicky started with '{}' (volume: {})",
        cfg.sound_pack, cfg.volume
    );

    let mut playback = PlaybackControl::default();
    #[cfg(target_os = "macos")]
    let mut audio_pending: Option<(Option<ipc::Request>, crate::macos_audio::PendingReply)> = None;

    #[cfg(target_os = "linux")]
    let mut audio_pending: Option<(
        ipc::Request,
        mpsc::Receiver<std::result::Result<crate::linux_audio::Reply, String>>,
    )> = None;

    // Main event loop
    loop {
        #[cfg(target_os = "macos")]
        {
            refresh_audio(&mut player, &mut playback);
            if let Some((request, response)) = &mut audio_pending {
                match response.try_recv() {
                    Ok(result) => {
                        refresh_audio(&mut player, &mut playback);
                        let (request, _) = audio_pending.take().expect("pending audio request");
                        let response = match result {
                            Ok(crate::macos_audio::Reply::Outputs(list)) => {
                                request.map(|mut request| request.outputs(list))
                            }
                            Ok(crate::macos_audio::Reply::Changed(next)) => {
                                cfg = next;
                                request.map(|mut request| {
                                    request.audio(player.status(playback.paused))
                                })
                            }
                            Ok(crate::macos_audio::Reply::Retrying) => request
                                .map(|mut request| request.audio(player.status(playback.paused))),
                            Err(error) => request.map(|mut request| request.reject(error)),
                        };
                        if let Some(Err(error)) = response {
                            eprintln!("Failed to respond to audio request: {error:#}");
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        let (request, _) = audio_pending.take().expect("pending audio request");
                        if let Some(mut request) = request {
                            let _ = request.reject("Core Audio worker stopped");
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) if request.is_some() && response.expired() => {
                        let cancelled = response.cancel();
                        let mut request = request.take().expect("pending IPC request");
                        if cancelled {
                            audio_pending = None;
                            let _ = request.reject("Core Audio request timed out");
                        } else {
                            // A settings write already started. Bound the IPC wait,
                            // but serialize writes until the worker reports its result.
                            let _ = request.reject("Core Audio request timed out while applying settings; check status");
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => (),
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            refresh_audio(&mut player, &mut playback);
            if let Some((_, response)) = &audio_pending {
                match response.try_recv() {
                    Ok(result) => {
                        refresh_audio(&mut player, &mut playback);
                        let (mut request, _) = audio_pending.take().expect("pending audio request");
                        let response = match result {
                            Ok(crate::linux_audio::Reply::Outputs(list)) => request.outputs(list),
                            Ok(crate::linux_audio::Reply::Changed(next)) => {
                                cfg = next;
                                request.audio(player.status(playback.paused))
                            }
                            Ok(crate::linux_audio::Reply::Retrying) => {
                                request.audio(player.status(playback.paused))
                            }
                            Err(error) => request.reject(error),
                        };
                        if let Err(error) = response {
                            eprintln!("Failed to respond to audio request: {error:#}");
                        }
                    }
                    Err(mpsc::TryRecvError::Disconnected) => {
                        let (mut request, _) = audio_pending.take().expect("pending audio request");
                        let _ = request.reject("Linux audio worker stopped");
                    }
                    Err(mpsc::TryRecvError::Empty) => (),
                }
            }
        }
        if let Ok(error) = listener_error_rx.try_recv() {
            return Err(error.context("key listener stopped"));
        }
        // Check for IPC commands (non-blocking)
        while let Ok(mut request) = ipc_rx.try_recv() {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            if audio_pending.is_some()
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
                    .reject("audio settings change is still in progress; retry after it completes");
                continue;
            }
            match request.command.clone() {
                ipc::Command::Stop => {
                    let _ = request.acknowledge();
                    if benchmark && !latencies.is_empty() {
                        print_latency_summary(&latencies);
                    }
                    return Ok(());
                }
                ipc::Command::Switch { pack: name } => {
                    let result = switch_pack(
                        &mut cfg,
                        &mut pack,
                        &name,
                        &sound_roots,
                        config::Config::save,
                    );
                    let response = match &result {
                        Ok(()) => request.acknowledge(),
                        Err(error) => request.reject(format!("{error:#}")),
                    };
                    if let Err(error) = result {
                        eprintln!("Failed to switch to '{name}': {error:#}");
                    } else {
                        eprintln!("Switched to '{name}'");
                    }
                    if let Err(error) = response {
                        eprintln!("Failed to respond to switch request: {error:#}");
                    }
                }
                ipc::Command::Volume { level } => {
                    let result = set_config_volume(&mut cfg, level, config::Config::save);
                    let response = match &result {
                        Ok(volume) => {
                            player.set_volume(*volume);
                            request.acknowledge()
                        }
                        Err(error) => request.reject(format!("{error:#}")),
                    };
                    if let Err(error) = result {
                        eprintln!("Failed to set volume: {error:#}");
                    }
                    if let Err(error) = response {
                        eprintln!("Failed to respond to volume request: {error:#}");
                    }
                }
                ipc::Command::Pause | ipc::Command::Resume => {
                    player.clear();
                    playback.set_paused(matches!(request.command, ipc::Command::Pause));
                    let _ = request.acknowledge();
                }
                ipc::Command::PlaybackStatus => {
                    let _ = request.playback(ipc::PlaybackState {
                        sound_pack: cfg.sound_pack.clone(),
                        volume: cfg.volume,
                        paused: playback.paused,
                    });
                }
                ipc::Command::Audio { command } => {
                    #[cfg(target_os = "linux")]
                    {
                        if command == crate::audio::AudioCommand::Status {
                            refresh_audio(&mut player, &mut playback);
                            let _ = request.audio(player.status(playback.paused));
                        } else {
                            match player.submit(command, &cfg) {
                                Ok(response) => audio_pending = Some((request, response)),
                                Err(error) => {
                                    let _ = request.reject(format!("{error:#}"));
                                }
                            }
                        }
                    }
                    #[cfg(target_os = "macos")]
                    {
                        if command == crate::audio::AudioCommand::Status {
                            refresh_audio(&mut player, &mut playback);
                            let _ = request.audio(player.status(playback.paused));
                        } else {
                            match player.submit(command, &cfg) {
                                Ok(response) => audio_pending = Some((Some(request), response)),
                                Err(error) => {
                                    let _ = request.reject(format!("{error:#}"));
                                }
                            }
                        }
                    }
                    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
                    {
                        use crate::audio::{AudioCommand, AudioStatus, Availability};
                        let result = command.validate().and_then(|_| match command {
                        AudioCommand::Status => Ok(()),
                        AudioCommand::FollowDefault => {
                            let mut next = cfg.clone();
                            next.audio_output = Default::default();
                            next.save()?;
                            cfg = next;
                            Ok(())
                        }
                        AudioCommand::Retry => anyhow::bail!("audio retry is not supported by this adapter yet; stop and start the service"),
                        _ => Err(crate::audio::unsupported_selection()),
                    });
                        match result {
                            Ok(()) => {
                                let _ = request.audio(AudioStatus {
                                    schema_version: 1,
                                    requested: Some(cfg.audio_output.clone()),
                                    active: None,
                                    availability: Availability::Available,
                                    manual_paused: playback.paused,
                                    can_select: false,
                                    can_enumerate: false,
                                    can_retry: false,
                                });
                            }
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

        // Play sounds for key events (non-blocking, drain all pending)
        while let Ok(key_event) = key_rx.try_recv() {
            if !playback.accepts(key_event.timestamp) {
                continue;
            }
            if let Some(samples) = pack.samples.get(key_event.key_name) {
                if is_function_key(key_event.key_name) {
                    player.play_with_volume(
                        samples,
                        pack.channels,
                        pack.sample_rate,
                        key_playback_volume(cfg.volume, key_event.key_name),
                    );
                } else {
                    player.play(samples, pack.channels, pack.sample_rate);
                }

                if benchmark {
                    let latency_us = key_event.timestamp.elapsed().as_micros() as f64;
                    let latency_ms = latency_us / 1000.0;
                    latencies.push(latency_ms);
                    eprintln!(
                        "[{}] {:.2}ms  (avg: {:.2}ms, min: {:.2}ms, max: {:.2}ms, n={})",
                        key_event.key_name,
                        latency_ms,
                        latencies.iter().sum::<f64>() / latencies.len() as f64,
                        latencies.iter().cloned().fold(f64::INFINITY, f64::min),
                        latencies.iter().cloned().fold(f64::NEG_INFINITY, f64::max),
                        latencies.len(),
                    );
                }
            }
        }

        // Small sleep to avoid busy-spinning
        thread::sleep(std::time::Duration::from_micros(500));
    }
}

#[cfg(target_os = "macos")]
fn refresh_audio(player: &mut crate::macos_audio::Player, playback: &mut PlaybackControl) {
    if player.poll() {
        playback.accept_events_since = std::time::Instant::now();
    }
}

#[cfg(target_os = "linux")]
fn refresh_audio(player: &mut crate::linux_audio::Player, playback: &mut PlaybackControl) {
    if player.poll() {
        playback.accept_events_since = std::time::Instant::now();
    }
}

struct PlaybackControl {
    paused: bool,
    accept_events_since: std::time::Instant,
}

impl Default for PlaybackControl {
    fn default() -> Self {
        Self {
            paused: false,
            accept_events_since: std::time::Instant::now(),
        }
    }
}

impl PlaybackControl {
    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        self.accept_events_since = std::time::Instant::now();
    }

    fn accepts(&self, timestamp: std::time::Instant) -> bool {
        !self.paused && timestamp >= self.accept_events_since
    }
}

fn print_latency_summary(latencies: &[f64]) {
    let n = latencies.len();
    let avg = latencies.iter().sum::<f64>() / n as f64;
    let min = latencies.iter().cloned().fold(f64::INFINITY, f64::min);
    let max = latencies.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let mut sorted = latencies.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p50 = sorted[n / 2];
    let p95 = sorted[(n as f64 * 0.95) as usize];
    let p99 = sorted[(n as f64 * 0.99) as usize];

    eprintln!("\n=== Latency Summary ({} keypresses) ===", n);
    eprintln!("  avg:  {:.2}ms", avg);
    eprintln!("  min:  {:.2}ms", min);
    eprintln!("  max:  {:.2}ms", max);
    eprintln!("  p50:  {:.2}ms", p50);
    eprintln!("  p95:  {:.2}ms", p95);
    eprintln!("  p99:  {:.2}ms", p99);
}

fn switch_pack(
    config: &mut config::Config,
    pack: &mut soundpack::SoundPack,
    name: &str,
    roots: &[std::path::PathBuf],
    persist: impl FnOnce(&config::Config) -> Result<()>,
) -> Result<()> {
    let path = config::resolve_sound_pack(name, roots)
        .with_context(|| format!("sound pack '{name}' not found"))?;
    let new_pack = soundpack::SoundPack::load(&path)?;
    let next = config::Config {
        sound_pack: name.to_string(),
        volume: config.volume,
        audio_output: config.audio_output.clone(),
    };
    persist(&next)?;
    *config = next;
    *pack = new_pack;
    Ok(())
}

fn set_config_volume(
    config: &mut config::Config,
    level: f32,
    save: impl FnOnce(&config::Config) -> Result<()>,
) -> Result<f32> {
    if !level.is_finite() || !(0.0..=1.0).contains(&level) {
        bail!("Volume must be between 0.0 and 1.0");
    }
    let next = config::Config {
        sound_pack: config.sound_pack.clone(),
        volume: level,
        audio_output: config.audio_output.clone(),
    };
    save(&next)?;
    *config = next;
    Ok(level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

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
    fn function_key_boost_respects_volume_boundaries() {
        assert_eq!(key_playback_volume(0.25, "F1"), 0.45);
        assert_eq!(key_playback_volume(0.8, "F12"), 1.0);
        assert_eq!(key_playback_volume(1.0, "F1"), 1.0);
        assert_eq!(key_playback_volume(0.25, "A"), 0.25);
        assert_eq!(key_playback_volume(0.25, "NEXTSONG"), 0.25);
    }

    #[test]
    fn failed_switch_persistence_does_not_change_runtime_or_config() -> Result<()> {
        let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let roots = [manifest.join("sounds")];
        let mut config = config::Config {
            sound_pack: "eg-oreo".to_string(),
            volume: 0.5,
            audio_output: Default::default(),
        };
        let mut pack = soundpack::SoundPack::load(&roots[0].join("eg-oreo"))?;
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
        };
        let mut pack = soundpack::SoundPack::load(&roots[0].join("eg-oreo"))?;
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
