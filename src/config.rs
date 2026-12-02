use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod unix;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub use unix::{
    available_sound_packs, ensure_runtime_dir, resolve_sound_pack, runtime_dir, socket_path,
    sound_roots,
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
