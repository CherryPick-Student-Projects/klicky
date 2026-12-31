use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use unix::{
    available_sound_packs, config_path, ensure_runtime_dir, resolve_sound_pack, runtime_dir,
    socket_path, sound_roots, update_directory,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    pub sound_pack: String,
    #[serde(serialize_with = "serialize_volume")]
    pub volume: f32,
    #[serde(
        default,
        skip_serializing_if = "crate::audio::OutputPreference::is_default"
    )]
    pub audio_output: crate::audio::OutputPreference,
    #[serde(default, skip_serializing_if = "UpdatePreferences::is_default")]
    pub updates: UpdatePreferences,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UpdatePreferences {
    pub automatic: bool,
}

impl Default for UpdatePreferences {
    fn default() -> Self {
        Self { automatic: true }
    }
}

impl UpdatePreferences {
    pub fn is_default(&self) -> bool {
        self.automatic
    }
}

/// TOML stores floats as f64, which turns an f32 `0.8` into `0.800000011920929`.
/// Save the shortest decimal that reads back as the same f32 instead.
fn serialize_volume<S: serde::Serializer>(volume: &f32, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_f64(volume.to_string().parse().unwrap_or(f64::from(*volume)))
}

impl Default for Config {
    fn default() -> Self {
        Config {
            sound_pack: "eg-oreo".to_string(),
            volume: 0.8,
            audio_output: Default::default(),
            updates: Default::default(),
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<()> {
        if !self.volume.is_finite() || !(0.0..=1.0).contains(&self.volume) {
            bail!("configured volume must be between 0.0 and 1.0");
        }
        self.audio_output.validate()
    }
}

#[cfg(test)]
mod tests {
    use super::Config;

    #[test]
    fn automatic_update_default_and_opt_out_survive_playback_round_trips() {
        let legacy: Config = toml::from_str("sound_pack='eg-oreo'\nvolume=0.1").unwrap();
        assert!(legacy.updates.automatic);
        let mut opted_out = legacy;
        opted_out.updates.automatic = false;
        opted_out.sound_pack = "another-pack".into();
        opted_out.volume = 0.5;
        opted_out.audio_output = crate::audio::OutputPreference::Device {
            backend: crate::audio::Backend::Wasapi,
            id: "fixture-output".into(),
        };
        let saved = toml::to_string_pretty(&opted_out).unwrap();
        let roundtrip: Config = toml::from_str(&saved).unwrap();
        assert!(!roundtrip.updates.automatic);
        assert_eq!(roundtrip.sound_pack, "another-pack");
        assert_eq!(roundtrip.audio_output, opted_out.audio_output);
        assert!(!toml::to_string(&Config::default())
            .unwrap()
            .contains("[updates]"));
    }

    #[test]
    fn saved_volume_uses_the_shortest_decimal() {
        for (volume, text) in [
            (0.8, "0.8"),
            (0.04, "0.04"),
            (0.125, "0.125"),
            (0.999, "0.999"),
            (0.0, "0.0"),
            (1.0, "1.0"),
        ] {
            let config = Config {
                volume,
                ..Config::default()
            };
            let saved = toml::to_string_pretty(&config).unwrap();
            let line = format!("volume = {text}");
            assert!(saved.lines().any(|saved| saved == line), "{saved}");
            let loaded: Config = toml::from_str(&saved).unwrap();
            assert_eq!(loaded.volume, volume);
        }

        for step in 0..=1000 {
            let volume = step as f32 / 1000.0;
            let config = Config {
                volume,
                ..Config::default()
            };
            let loaded: Config = toml::from_str(&toml::to_string_pretty(&config).unwrap()).unwrap();
            assert_eq!(loaded.volume, volume, "step {step}");
        }
    }
}
