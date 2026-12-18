//! Shared sound/input types and platform application entrypoints for Klicky.

pub mod audio;
#[cfg(any(target_os = "linux", target_os = "macos", test))]
mod audio_request;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod cli;
mod config;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod engine;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod ipc;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod lifecycle;
#[cfg(target_os = "linux")]
mod linux_audio;
mod listener;
#[cfg(target_os = "macos")]
mod macos_audio;
#[cfg(target_os = "macos")]
mod media_keys;
#[cfg(any(target_os = "windows", target_os = "macos"))]
mod native_sink;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
mod path_report;
mod playback;
mod player;
pub mod quiet;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod service;
mod soundpack;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix_audio;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix_command;
#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub mod update;
#[cfg(target_os = "windows")]
pub mod windows;

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use cli::run as run_cli;
pub use config::{Config, UpdatePreferences};
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use engine::run as run_engine;
pub use listener::{KeyEvent, KeySender};
pub use player::Player;
pub use soundpack::SoundPack;
#[cfg(target_os = "windows")]
pub use windows::cli::run as run_cli;

/// Report an unavailable application runtime without opening input or audio.
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub fn run_cli() -> anyhow::Result<()> {
    anyhow::bail!(
        "Klicky's application runtime is not yet available on {}. Windows qualification uses the separate tools/windows-qualification executable.",
        std::env::consts::OS
    )
}
