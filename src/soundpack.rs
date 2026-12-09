use std::collections::HashMap;
use std::fs::File;
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use serde::Deserialize;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::DecoderOptions;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

#[cfg(target_os = "windows")]
#[path = "soundpack/bounded.rs"]
mod bounded;

const TARGET_PEAK: f32 = i16::MAX as f32 * 0.85;
const MAX_NORMALIZATION_GAIN: f32 = 6.0;

#[derive(Debug, Deserialize)]
struct SoundConfig {
    defines: HashMap<String, [u64; 2]>,
}

pub struct SoundPack {
    pub samples: HashMap<String, Arc<Vec<i16>>>,
    pub channels: u16,
    pub sample_rate: u32,
}

impl SoundPack {
    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_cancellable(dir, &|| false)
    }

    pub(crate) fn load_cancellable(dir: &Path, cancelled: &impl Fn() -> bool) -> Result<Self> {
        anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
        let config_path = dir.join("config.json");
        let config_file =
            File::open(&config_path).with_context(|| format!("open {}", config_path.display()))?;
        anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
        let config: SoundConfig = serde_json::from_reader(config_file)
            .with_context(|| format!("read {}", config_path.display()))?;

        let ogg_path = dir.join("sound.ogg");
        let (all_samples, channels, sample_rate) = decode_ogg_cancellable(&ogg_path, cancelled)
            .with_context(|| format!("load {}", ogg_path.display()))?;

        let mut key_samples = HashMap::new();

        for (key_name, [start_ms, duration_ms]) in &config.defines {
            anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
            let range = sample_range(
                *start_ms,
                *duration_ms,
                sample_rate,
                channels,
                all_samples.len(),
            );
            if range.start < all_samples.len() {
                let mut samples = all_samples[range].to_vec();
                normalize_cancellable(&mut samples, cancelled)?;
                key_samples.insert(key_name.clone(), Arc::new(samples));
            }
        }

        Ok(SoundPack {
            samples: key_samples,
            channels,
            sample_rate,
        })
    }
}

fn sample_range(
    start_ms: u64,
    duration_ms: u64,
    sample_rate: u32,
    channels: u16,
    sample_count: usize,
) -> Range<usize> {
    let channels = usize::from(channels);
    let frame_count = sample_count.checked_div(channels).unwrap_or(0);
    // Round to complete frames before converting to interleaved sample offsets.
    let frames = |ms: u64| {
        let count = u128::from(ms) * u128::from(sample_rate) / 1000;
        usize::try_from(count)
            .unwrap_or(frame_count)
            .min(frame_count)
    };
    let start = frames(start_ms);
    let end = start.saturating_add(frames(duration_ms)).min(frame_count);
    start * channels..end * channels
}

#[cfg(any(test, target_os = "windows"))]
fn normalize_samples(samples: &mut [i16]) {
    normalize_cancellable(samples, &|| false).expect("uncancelled normalization");
}

fn normalize_cancellable(samples: &mut [i16], cancelled: &impl Fn() -> bool) -> Result<()> {
    let mut peak = 0i32;
    for chunk in samples.chunks(8192) {
        anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
        peak = peak.max(
            chunk
                .iter()
                .map(|sample| i32::from(*sample).abs())
                .max()
                .unwrap_or(0),
        );
    }
    let peak = peak as f32;
    if peak == 0.0 {
        return Ok(());
    }

    let gain = (TARGET_PEAK / peak).clamp(1.0, MAX_NORMALIZATION_GAIN);
    if gain == 1.0 {
        return Ok(());
    }

    for chunk in samples.chunks_mut(8192) {
        anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
        for sample in chunk {
            *sample = (f32::from(*sample) * gain).clamp(i16::MIN as f32, i16::MAX as f32) as i16;
        }
    }
    Ok(())
}

#[cfg(test)]
fn decode_ogg_fully(path: &Path) -> Result<(Vec<i16>, u16, u32)> {
    decode_ogg_cancellable(path, &|| false)
}

fn decode_ogg_cancellable(
    path: &Path,
    cancelled: &impl Fn() -> bool,
) -> Result<(Vec<i16>, u16, u32)> {
    anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
    let file = File::open(path)?;
    anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    hint.with_extension("ogg");

    let probed = symphonia::default::get_probe().format(
        &hint,
        mss,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;

    let mut format = probed.format;
    let track = format.default_track().context("no default track")?;
    let codec_params = track.codec_params.clone();

    let sample_rate = codec_params.sample_rate.context("no sample rate")?;
    let channels = codec_params
        .channels
        .map(|c| c.count() as u16)
        .context("no channels")?;

    let mut decoder =
        symphonia::default::get_codecs().make(&codec_params, &DecoderOptions::default())?;

    let mut all_samples = Vec::new();

    loop {
        anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(symphonia::core::errors::Error::IoError(_)) => break,
            Err(e) => return Err(e.into()),
        };

        let decoded = decoder.decode(&packet)?;
        let mut sample_buf = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
        sample_buf.copy_interleaved_ref(decoded);
        all_samples.extend_from_slice(sample_buf.samples());
    }

    Ok((all_samples, channels, sample_rate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::{fs, io};

    struct PackFixture(PathBuf);

    impl PackFixture {
        fn new() -> io::Result<Self> {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir();
            loop {
                let path = root.join(format!(
                    "klicky sound pack 音-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed),
                ));
                match fs::create_dir(&path) {
                    Ok(()) => return Ok(Self(path)),
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(error) => return Err(error),
                }
            }
        }
    }

    impl Drop for PackFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn pack_fixture_is_removed_during_unwind() -> Result<()> {
        let fixture = PackFixture::new()?;
        let dir = fixture.0.clone();
        fs::write(dir.join("config.json"), b"fixture")?;
        let result = std::panic::catch_unwind(move || {
            let _fixture = fixture;
            panic!("fixture cleanup test");
        });
        assert!(result.is_err());
        assert!(!dir.exists());
        Ok(())
    }

    #[test]
    fn loader_errors_name_the_pack_file_and_keep_the_cause() -> Result<()> {
        let fixture = PackFixture::new()?;
        let dir = &fixture.0;
        let config_path = dir.join("config.json");
        let audio_path = dir.join("sound.ogg");
        let good_config = br#"{"defines":{"KeyA":[6,7]}}"#;
        let loaders: &[fn(&Path) -> Result<SoundPack>] = &[
            SoundPack::load,
            #[cfg(target_os = "windows")]
            |path| SoundPack::load_bounded(path, &|| false),
        ];

        let load_errors = |path: &Path| {
            loaders
                .iter()
                .map(|load| {
                    let error = load(dir).err().expect("loading should fail");
                    assert!(
                        format!("{error:#}").contains(&path.display().to_string()),
                        "missing file context: {error:#}"
                    );
                    error
                })
                .collect::<Vec<_>>()
        };
        for error in load_errors(&config_path) {
            assert_eq!(
                error.downcast_ref::<io::Error>().map(io::Error::kind),
                Some(io::ErrorKind::NotFound)
            );
        }
        assert!(!config_path.exists());

        let invalid_json = b"{";
        fs::write(&config_path, invalid_json)?;
        for error in load_errors(&config_path) {
            assert!(error.downcast_ref::<serde_json::Error>().is_some());
        }
        assert_eq!(fs::read(&config_path)?, invalid_json);

        fs::write(&config_path, good_config)?;
        for error in load_errors(&audio_path) {
            assert_eq!(
                error.downcast_ref::<io::Error>().map(io::Error::kind),
                Some(io::ErrorKind::NotFound)
            );
        }
        assert!(!audio_path.exists());

        let invalid_audio = b"not an Ogg stream";
        fs::write(&audio_path, invalid_audio)?;
        for (index, error) in load_errors(&audio_path).into_iter().enumerate() {
            if index == 0 {
                assert!(error
                    .downcast_ref::<symphonia::core::errors::Error>()
                    .is_some());
            } else {
                assert_eq!(error.root_cause().to_string(), "truncated Ogg page header");
            }
        }
        assert_eq!(fs::read(&config_path)?, good_config);
        assert_eq!(fs::read(&audio_path)?, invalid_audio);
        Ok(())
    }

    #[test]
    fn stereo_slices_start_and_end_on_complete_frames() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("klicky-stereo-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let result = (|| -> Result<()> {
            let audio = dir.join("sound.ogg");
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/cherrymx-black-abs/sound.ogg"),
                &audio,
            )?;
            std::fs::write(dir.join("config.json"), r#"{"defines":{"test":[6,7]}}"#)?;
            let (pcm, channels, sample_rate) = decode_ogg_fully(&audio)?;
            assert_eq!((channels, sample_rate), (2, 44_100));
            // 6 ms starts at frame 264, and 7 ms spans 308 frames.
            let mut expected = pcm[528..1144].to_vec();
            normalize_samples(&mut expected);
            assert!(
                SoundPack::load(&dir)?.samples["test"].as_slice() == expected,
                "regular loader did not preserve the interleaved frames"
            );
            #[cfg(target_os = "windows")]
            assert!(
                SoundPack::load_bounded(&dir, &|| false)?.samples["test"].as_slice() == expected,
                "bounded loader did not preserve the interleaved frames",
            );
            Ok(())
        })();
        std::fs::remove_dir_all(dir)?;
        result
    }

    #[test]
    fn extreme_timing_ranges_do_not_panic_or_wrap() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("klicky-pack-range-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let result = (|| -> Result<()> {
            std::fs::copy(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/eg-oreo/sound.ogg"),
                dir.join("sound.ogg"),
            )?;
            std::fs::write(
                dir.join("config.json"),
                format!(
                    r#"{{"defines":{{"long":[1,{0}],"outside":[{0},{0}],"normal":[0,1]}}}}"#,
                    u64::MAX
                ),
            )?;
            let pack = SoundPack::load(&dir)?;
            assert!(!pack.samples["long"].is_empty());
            assert!(!pack.samples["normal"].is_empty());
            assert!(!pack.samples.contains_key("outside"));
            Ok(())
        })();
        std::fs::remove_dir_all(dir)?;
        result
    }

    #[test]
    fn normalization_boosts_quiet_samples_without_clipping_loud_ones() {
        let mut quiet = [1000, -1000, 0];
        normalize_samples(&mut quiet);
        assert_eq!(quiet, [6000, -6000, 0]);

        let mut loud = [30000, -30000];
        normalize_samples(&mut loud);
        assert_eq!(loud, [30000, -30000]);
    }

    #[test]
    fn normalization_accepts_empty_input() {
        let mut empty: [i16; 0] = [];
        normalize_samples(&mut empty);
        assert!(empty.is_empty());
    }

    #[test]
    fn normalization_keeps_silence_silent() {
        let mut silence = [0i16; 64];
        normalize_samples(&mut silence);
        assert!(silence.iter().all(|sample| *sample == 0));
    }

    #[test]
    fn normalization_leaves_full_scale_samples_untouched() {
        for original in [
            [i16::MAX, i16::MAX],
            [i16::MIN, i16::MIN],
            [i16::MIN, i16::MAX],
            [i16::MAX, i16::MIN],
        ] {
            let mut samples = original;
            normalize_samples(&mut samples);
            assert_eq!(samples, original);
        }
    }

    #[test]
    fn normalization_keeps_silence_next_to_a_full_scale_sample() {
        let mut samples = [0, 0, i16::MIN, 0, i16::MAX, 0];
        normalize_samples(&mut samples);
        assert_eq!(samples, [0, 0, i16::MIN, 0, i16::MAX, 0]);
    }
}
