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

#[cfg(any(
    target_os = "windows",
    target_os = "linux",
    target_os = "macos",
    feature = "pack-prototype"
))]
#[path = "soundpack/bounded.rs"]
mod bounded;

// Internal contract only until playback integration is agreed in #395.
#[cfg_attr(not(test), allow(dead_code))]
#[path = "soundpack/overrides.rs"]
pub(crate) mod overrides;

const TARGET_PEAK: f32 = i16::MAX as f32 * 0.85;
const MAX_NORMALIZATION_GAIN: f32 = 6.0;

#[derive(Debug, Deserialize)]
struct SoundConfig {
    defines: HashMap<String, [u64; 2]>,
}

type DecodedAudio = (Vec<i16>, u16, u32);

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
        let decoded = decode_ogg_cancellable(&ogg_path, cancelled)
            .with_context(|| format!("load {}", ogg_path.display()))?;

        Self::prepare(config, decoded, cancelled, None)
    }

    fn prepare(
        config: SoundConfig,
        (all_samples, channels, sample_rate): DecodedAudio,
        cancelled: &impl Fn() -> bool,
        prepared_limit: Option<usize>,
    ) -> Result<Self> {
        let mut key_samples = HashMap::new();
        let mut prepared_count = 0;

        for (key_name, [start_ms, duration_ms]) in config.defines {
            anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
            let range = sample_range(
                start_ms,
                duration_ms,
                sample_rate,
                channels,
                all_samples.len(),
            );
            if range.start < all_samples.len() {
                if let Some(limit) = prepared_limit {
                    anyhow::ensure!(
                        range.len() <= limit.saturating_sub(prepared_count),
                        "prepared sound-pack samples exceed the offline validation limit"
                    );
                    prepared_count += range.len();
                }
                let mut samples = all_samples[range].to_vec();
                normalize_cancellable(&mut samples, cancelled)?;
                key_samples.insert(key_name, Arc::new(samples));
            }
        }

        Ok(SoundPack {
            samples: key_samples,
            channels,
            sample_rate,
        })
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl SoundPack {
    /// Keep the offline validator and the reference loader independent of playback policy.
    pub(crate) fn load_for_playback(dir: &Path, cancelled: &impl Fn() -> bool) -> Result<Self> {
        #[cfg(feature = "pack-prototype")]
        return Self::load_budgeted(dir, cancelled);
        #[cfg(not(feature = "pack-prototype"))]
        Self::load_cancellable(dir, cancelled)
    }

    /// Uses the regular Unix format and slice rules within offline resource limits.
    pub(crate) fn load_for_validation(dir: &Path) -> Result<Self> {
        use std::io::Cursor;

        const MIB: usize = 1024 * 1024;
        const MAX_PCM_SAMPLES: usize = 256 * MIB / size_of::<i16>();

        let config_path = dir.join("config.json");
        let config = serde_json::from_slice(&read_validation_file(&config_path, MIB)?)
            .with_context(|| format!("read {}", config_path.display()))?;
        let ogg_path = dir.join("sound.ogg");
        let source = MediaSourceStream::new(
            Box::new(Cursor::new(read_validation_file(&ogg_path, 32 * MIB)?)),
            Default::default(),
        );
        let decoded = decode(source, &|| false, Some(MAX_PCM_SAMPLES))
            .with_context(|| format!("load {}", ogg_path.display()))?;
        Self::prepare(config, decoded, &|| false, Some(MAX_PCM_SAMPLES))
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn read_validation_file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    use std::io::Read;

    let file = open_validation_file(path).with_context(|| format!("open {}", path.display()))?;
    let metadata = file.metadata()?;
    let exceeds_limit = || {
        format!(
            "{} exceeds the {limit}-byte validation limit",
            path.display()
        )
    };
    anyhow::ensure!(metadata.len() <= limit as u64, "{}", exceeds_limit());
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .with_context(|| format!("read {}", path.display()))?;
    anyhow::ensure!(bytes.len() <= limit, "{}", exceeds_limit());
    Ok(bytes)
}

#[cfg(target_os = "linux")]
fn open_validation_file(path: &Path) -> Result<File> {
    use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};

    // O_PATH obtains a reference without invoking a device or FIFO open handler.
    let handle = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_NOFOLLOW)
        .open(path)?;
    anyhow::ensure!(handle.metadata()?.is_file(), "input is not a regular file");
    Ok(File::open(format!("/proc/self/fd/{}", handle.as_raw_fd()))?)
}

#[cfg(target_os = "macos")]
fn open_validation_file(path: &Path) -> Result<File> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    // Requires a stable path (docs/CLI.md). The identity check cannot prevent
    // a substituted device's open handler from running before the check.
    let before = std::fs::symlink_metadata(path)?;
    anyhow::ensure!(before.is_file(), "input is not a regular file");
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let after = file.metadata()?;
    anyhow::ensure!(
        after.is_file() && before.dev() == after.dev() && before.ino() == after.ino(),
        "validation input changed while opening"
    );
    Ok(file)
}

fn reserve_samples(buffer: &mut Vec<i16>, incoming: usize, limit: usize, kind: &str) -> Result<()> {
    anyhow::ensure!(
        incoming <= limit.saturating_sub(buffer.len()),
        "{kind} sound-pack samples exceed the offline validation limit"
    );
    let required = buffer.len() + incoming;
    if required > buffer.capacity() {
        let capacity = buffer.capacity().saturating_mul(2).max(required).min(limit);
        buffer.try_reserve_exact(capacity - buffer.len())?;
    }
    Ok(())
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
fn decode_ogg_fully(path: &Path) -> Result<DecodedAudio> {
    decode_ogg_cancellable(path, &|| false)
}

fn decode_ogg_cancellable(path: &Path, cancelled: &impl Fn() -> bool) -> Result<DecodedAudio> {
    anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
    let file = File::open(path)?;
    anyhow::ensure!(!cancelled(), "Sound-pack preparation cancelled");
    let source = MediaSourceStream::new(Box::new(file), Default::default());
    decode(source, cancelled, None)
}

// Symphonia 0.5 stores the 30-byte Vorbis identification header immediately
// before the setup packet. Walk its codebooks without allocating their tables.
fn check_vorbis_setup(headers: &[u8]) -> Result<()> {
    use symphonia::core::io::{BitReaderRtl, ReadBitsRtl};

    let setup = headers
        .get(30..)
        .and_then(|data| data.strip_prefix(b"\x05vorbis"))
        .context("missing Vorbis setup header")?;
    let mut bits = BitReaderRtl::new(setup);
    let mut entries_left = 1_u32 << 20;
    let mut values_left = 8_u32 << 20;
    let count = bits.read_bits_leq32(8)? + 1;
    for _ in 0..count {
        anyhow::ensure!(
            bits.read_bits_leq32(24)? == 0x564342,
            "invalid Vorbis codebook"
        );
        let dimensions = bits.read_bits_leq32(16)?;
        let entries = bits.read_bits_leq32(24)?;
        anyhow::ensure!(dimensions > 0 && entries > 0, "empty Vorbis codebook");
        entries_left = entries_left
            .checked_sub(entries)
            .context("Vorbis codebook entry limit exceeded")?;

        if bits.read_bool()? {
            // Ordered lengths encode one run per codeword length.
            let mut remaining = entries;
            let first = bits.read_bits_leq32(5)? + 1;
            for _ in first..=32 {
                let run = bits.read_bits_leq32(remaining.ilog2() + 1)?;
                remaining = remaining
                    .checked_sub(run)
                    .context("invalid Vorbis codeword run")?;
                if remaining == 0 {
                    break;
                }
            }
            anyhow::ensure!(remaining == 0, "invalid Vorbis codeword lengths");
        } else if bits.read_bool()? {
            for _ in 0..entries {
                if bits.read_bool()? {
                    bits.ignore_bits(5)?;
                }
            }
        } else {
            bits.ignore_bits(entries * 5)?;
        }

        let lookup = bits.read_bits_leq32(4)?;
        if lookup == 0 {
            continue;
        }
        anyhow::ensure!(lookup <= 2, "invalid Vorbis lookup type");
        // Both lookup types expand to one f32 per entry per dimension.
        let values = entries
            .checked_mul(dimensions)
            .context("Vorbis lookup size overflow")?;
        values_left = values_left
            .checked_sub(values)
            .context("Vorbis lookup limit exceeded")?;
        bits.ignore_bits(64)?;
        let width = bits.read_bits_leq32(4)? + 1;
        bits.ignore_bits(1)?;
        let packed = if lookup == 1 {
            // Match Symphonia's lookup1_values and check its integer power assertions.
            let n = (entries as f32).powf(1.0 / dimensions as f32).floor() as u32;
            anyhow::ensure!(
                n.checked_pow(dimensions).is_some_and(|v| v <= entries)
                    && (n + 1).checked_pow(dimensions).is_some_and(|v| v > entries),
                "invalid Vorbis lookup dimensions"
            );
            n
        } else {
            values
        };
        bits.ignore_bits(packed * width)?;
    }
    Ok(())
}

fn decode(
    source: MediaSourceStream,
    cancelled: &impl Fn() -> bool,
    decoded_limit: Option<usize>,
) -> Result<DecodedAudio> {
    let mut hint = Hint::new();
    hint.with_extension("ogg");

    let probed = symphonia::default::get_probe().format(
        &hint,
        source,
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

    if decoded_limit.is_some() && codec_params.codec == symphonia::core::codecs::CODEC_TYPE_VORBIS {
        check_vorbis_setup(
            codec_params
                .extra_data
                .as_deref()
                .context("missing Vorbis headers")?,
        )?;
    }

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
        if let Some(limit) = decoded_limit {
            let incoming = decoded
                .frames()
                .saturating_mul(decoded.spec().channels.count());
            reserve_samples(&mut all_samples, incoming, limit, "decoded")?;
        }
        let mut sample_buf = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
        sample_buf.copy_interleaved_ref(decoded);
        all_samples.extend_from_slice(sample_buf.samples());
    }

    Ok((all_samples, channels, sample_rate))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::{fs, io};

    #[test]
    fn validation_bounds_vorbis_codebooks_before_decoding() {
        let mut headers = vec![0; 30];
        headers.extend_from_slice(b"\x05vorbis\x00BCV");
        headers.extend_from_slice(&1_u16.to_le_bytes());
        headers.extend_from_slice(&((1_u32 << 20) + 1).to_le_bytes()[..3]);
        assert!(check_vorbis_setup(&headers)
            .unwrap_err()
            .to_string()
            .contains("entry limit"));

        headers.truncate(41);
        headers.extend_from_slice(&8193_u16.to_le_bytes());
        headers.extend_from_slice(&1024_u32.to_le_bytes()[..3]);
        // Dense, unordered lengths followed by a type 1 lookup.
        headers.extend_from_slice(&[0; 640]);
        headers.push(4);
        assert!(check_vorbis_setup(&headers)
            .unwrap_err()
            .to_string()
            .contains("lookup limit"));
        headers.pop();
        assert!(check_vorbis_setup(&headers).is_err());
    }

    #[test]
    fn bundled_vorbis_headers_fit_validation_budget() -> Result<()> {
        for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds"))? {
            let path = entry?.path().join("sound.ogg");
            if path.is_file() {
                let source =
                    MediaSourceStream::new(Box::new(File::open(&path)?), Default::default());
                decode(source, &|| false, Some(128 * 1024 * 1024))
                    .with_context(|| format!("validate {}", path.display()))?;
            }
        }
        Ok(())
    }

    pub(crate) struct PackFixture(pub(crate) PathBuf);

    impl PackFixture {
        pub(crate) fn new() -> io::Result<Self> {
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
            #[cfg(feature = "pack-prototype")]
            assert_eq!(
                SoundPack::load_budgeted(&dir, &|| false)?.samples["test"].as_slice(),
                expected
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
    fn regular_decoder_stops_between_packets() -> Result<()> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/cherrymx-black-abs/sound.ogg");
        let input = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
        let started = std::cell::Cell::new(false);
        let error = decode(input, &|| started.replace(true), None).unwrap_err();
        assert!(error.to_string().contains("cancelled"));
        Ok(())
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    #[test]
    fn validation_file_budget_is_inclusive() -> Result<()> {
        let fixture = PackFixture::new()?;
        let path = fixture.0.join("sound.ogg");
        fs::write(&path, b"1234")?;
        assert_eq!(read_validation_file(&path, 4)?, b"1234");
        assert!(read_validation_file(&path, 3)
            .unwrap_err()
            .to_string()
            .contains("3-byte validation limit"));
        Ok(())
    }

    #[test]
    fn validation_caps_decoding_and_accumulated_slices() -> Result<()> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/cherrymx-black-abs/sound.ogg");
        let input = MediaSourceStream::new(Box::new(File::open(&path)?), Default::default());
        let (pcm, _, _) = decode(input, &|| false, None)?;
        let source = || -> Result<_> {
            Ok(MediaSourceStream::new(
                Box::new(File::open(&path)?),
                Default::default(),
            ))
        };
        assert_eq!(
            decode(source()?, &|| false, Some(pcm.len()))?.0.len(),
            pcm.len()
        );
        let error = decode(source()?, &|| false, Some(pcm.len() - 1)).unwrap_err();
        assert!(error
            .to_string()
            .contains("decoded sound-pack samples exceed"));

        let config = || SoundConfig {
            defines: HashMap::from([("KeyA".into(), [0, 4]), ("KeyB".into(), [0, 4])]),
        };
        let decoded = || (vec![1; 4], 1, 1000);
        assert!(SoundPack::prepare(config(), decoded(), &|| false, Some(8)).is_ok());
        let result = SoundPack::prepare(config(), decoded(), &|| false, Some(7));
        assert!(
            matches!(result, Err(error) if error.to_string().contains("prepared sound-pack samples exceed"))
        );
        Ok(())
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
