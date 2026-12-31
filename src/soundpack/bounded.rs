//! Bounded sound-pack loading for Windows, Unix preflight and optional Unix playback.
use std::io::{Cursor, Read};

use anyhow::bail;
use symphonia::core::codecs::CODEC_TYPE_VORBIS;
use symphonia::core::errors::Error;

use super::*;

const MAX_JSON: usize = 1024 * 1024;
const MAX_COMPRESSED: usize = 32 * 1024 * 1024;
const MAX_PCM_SAMPLES: usize = 256 * 1024 * 1024 / size_of::<i16>();
const MAX_DEFINITIONS: usize = 512;

impl SoundPack {
    fn checked_input(
        dir: &Path,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(SoundConfig, DecodedAudio)> {
        let config_path = dir.join("config.json");
        let config_bytes = read_bounded(&config_path, MAX_JSON, cancelled)?;
        let config: SoundConfig = serde_json::from_slice(&config_bytes)
            .with_context(|| format!("parse {}", config_path.display()))?;
        if config.defines.is_empty() || config.defines.len() > MAX_DEFINITIONS {
            bail!("sound pack must define between 1 and 512 keys");
        }
        if config
            .defines
            .keys()
            .any(|key| key.is_empty() || key.len() > 64)
        {
            bail!("sound-pack key names must contain 1 to 64 bytes");
        }
        let ogg_path = dir.join("sound.ogg");
        let encoded = read_bounded(&ogg_path, MAX_COMPRESSED, cancelled)?;
        validate_ogg(&encoded, cancelled)
            .with_context(|| format!("validate {}", ogg_path.display()))?;
        let (pcm, channels, sample_rate) =
            decode(encoded, cancelled).with_context(|| format!("decode {}", ogg_path.display()))?;
        Ok((config, (pcm, channels, sample_rate)))
    }

    #[cfg(target_os = "windows")]
    /// Blocking and cancellable between file chunks, pages, packets and slices.
    /// Cancellation cannot forcibly interrupt an OS file read or codec call.
    pub(crate) fn load_bounded(dir: &Path, cancelled: &impl Fn() -> bool) -> Result<Self> {
        let (config, (pcm, channels, sample_rate)) = Self::checked_input(dir, cancelled)?;
        let mut samples = HashMap::new();
        let mut prepared = 0usize;
        for (name, [start_ms, duration_ms]) in config.defines {
            check(cancelled)?;
            let range = sample_range(start_ms, duration_ms, sample_rate, channels, pcm.len());
            if range.is_empty() {
                bail!("sound-pack key {name:?} has an empty or out-of-range sample");
            }
            prepared = prepared
                .checked_add(range.len())
                .context("prepared PCM size overflow")?;
            if prepared > MAX_PCM_SAMPLES {
                bail!("prepared sound-pack samples exceed 256 MiB");
            }
            let mut slice = Vec::new();
            slice.try_reserve_exact(range.len())?;
            slice.extend_from_slice(&pcm[range]);
            normalize_samples(&mut slice);
            samples.insert(name, Arc::new(slice));
        }
        check(cancelled)?;
        Ok(Self {
            samples,
            channels,
            sample_rate,
        })
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) struct PackBudget {
    pub keys: usize,
    pub decoded_bytes: usize,
    pub prepared_bytes: usize,
}

#[cfg(any(target_os = "linux", target_os = "macos", feature = "pack-prototype"))]
impl SoundPack {
    /// Run the playback checks without allocating or normalizing per-key PCM.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn check_budget(dir: &Path) -> Result<PackBudget> {
        let (config, audio) = Self::checked_input(dir, &|| false)?;
        let plan = Self::plan_ranges(config.defines, &audio, MAX_PCM_SAMPLES, &|| false)?;
        Ok(PackBudget {
            keys: plan.len(),
            decoded_bytes: audio.0.len() * size_of::<i16>(),
            prepared_bytes: plan.iter().map(|(_, range)| range.len()).sum::<usize>()
                * size_of::<i16>(),
        })
    }

    fn plan_ranges(
        definitions: impl IntoIterator<Item = (String, [u64; 2])>,
        (pcm, channels, sample_rate): &DecodedAudio,
        mut remaining: usize,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<(String, Range<usize>)>> {
        // Report the same first invalid mapping regardless of HashMap iteration order.
        let mut definitions: Vec<_> = definitions.into_iter().collect();
        definitions.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        // Charge each mapping before copying any samples, including aliases.
        let mut plan = Vec::with_capacity(definitions.len());
        for (name, [start, duration]) in definitions {
            check(cancelled)?;
            let range = sample_range(start, duration, *sample_rate, *channels, pcm.len());
            if range.is_empty() {
                bail!("empty or out-of-range sample for {name:?}")
            }
            remaining = remaining
                .checked_sub(range.len())
                .context("prepared PCM budget exceeded")?;
            plan.push((name, range));
        }
        Ok(plan)
    }
}

#[cfg(feature = "pack-prototype")]
impl SoundPack {
    /// Prepare a complete pack before the engine commits the switch.
    pub fn load_budgeted(dir: &Path, cancelled: &impl Fn() -> bool) -> Result<Self> {
        check(cancelled)?;
        let (config, audio) = Self::checked_input(dir, cancelled)?;
        Self::plan_samples(config, audio, MAX_PCM_SAMPLES, cancelled)
    }

    fn plan_samples(
        config: SoundConfig,
        audio: DecodedAudio,
        remaining: usize,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Self> {
        let plan = Self::plan_ranges(config.defines, &audio, remaining, cancelled)?;
        let (pcm, channels, sample_rate) = audio;
        let mut samples = HashMap::with_capacity(plan.len());
        let mut cache = HashMap::new();
        for (name, range) in plan {
            check(cancelled)?;
            let entry = match cache.entry(range.clone()) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    let mut data = Vec::new();
                    data.try_reserve_exact(range.len())?;
                    for chunk in pcm[range].chunks(32768) {
                        check(cancelled)?;
                        data.extend_from_slice(chunk);
                    }
                    normalize_cancellable(&mut data, cancelled)?;
                    e.insert(Arc::new(data))
                }
            };
            samples.insert(name, Arc::clone(entry));
        }
        check(cancelled)?;
        Ok(Self {
            samples,
            channels,
            sample_rate,
        })
    }
}

#[cfg(all(test, feature = "pack-prototype"))]
mod prototype_tests {
    use super::*;
    use std::cell::Cell;

    fn aliases() -> SoundConfig {
        SoundConfig {
            defines: HashMap::from([("A".into(), [1, 2]), ("B".into(), [1, 99])]),
        }
    }

    #[test]
    fn first_invalid_mapping_is_independent_of_input_order() {
        let audio = (vec![1, 2], 1, 1000);
        let definitions = [("Z".into(), [0, 0]), ("A".into(), [2, 1])];
        let error = SoundPack::plan_ranges(definitions, &audio, 2, &|| false).unwrap_err();
        assert_eq!(error.to_string(), r#"empty or out-of-range sample for "A""#);
    }

    #[test]
    fn charge_clipped_stereo_aliases_before_sharing() {
        let audio = (vec![1, 2, 3, 4, 5, 6], 2, 1000);
        let pack = SoundPack::plan_samples(aliases(), audio.clone(), 8, &|| false).unwrap();
        assert!(Arc::ptr_eq(&pack.samples["A"], &pack.samples["B"]));
        let mut expected = audio.0[2..].to_vec();
        normalize_samples(&mut expected);
        assert_eq!(*pack.samples["A"], expected);
        let err = SoundPack::plan_samples(aliases(), audio, 7, &|| false)
            .err()
            .unwrap();
        assert!(err.to_string().contains("budget exceeded"));
    }

    #[test]
    fn cancellation_during_copy_discards_the_pack() {
        let calls = Cell::new(0);
        let config = SoundConfig {
            defines: HashMap::from([("A".into(), [0, 70000])]),
        };
        let result = SoundPack::plan_samples(config, (vec![1; 70000], 1, 1000), 70000, &|| {
            calls.set(calls.get() + 1);
            calls.get() == 4
        });
        assert!(result.err().unwrap().to_string().contains("cancelled"));
    }
}

fn check(cancelled: &impl Fn() -> bool) -> Result<()> {
    if cancelled() {
        bail!("sound-pack preparation cancelled or expired");
    }
    Ok(())
}

fn read_bounded(path: &Path, limit: usize, cancelled: &impl Fn() -> bool) -> Result<Vec<u8>> {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let mut file =
        open_validation_file(path).with_context(|| format!("open {}", path.display()))?;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        check(cancelled)?;
        let count = file
            .read(&mut chunk)
            .with_context(|| format!("read {}", path.display()))?;
        if count == 0 {
            return Ok(bytes);
        }
        if count > limit.saturating_sub(bytes.len()) {
            bail!(
                "{} exceeds the {}-byte sound-pack limit",
                path.display(),
                limit
            );
        }
        bytes.try_reserve(count)?;
        bytes.extend_from_slice(&chunk[..count]);
    }
}

// Require one complete logical Ogg stream. CRC and EOS validation keep a
// truncated/corrupt stream from being accepted as the decoder's ordinary EOF.
fn validate_ogg(bytes: &[u8], cancelled: &impl Fn() -> bool) -> Result<()> {
    let mut offset = 0usize;
    let mut stream = None;
    let mut sequence = 0u32;
    let mut ended = false;
    let mut continued = false;
    while offset < bytes.len() {
        check(cancelled)?;
        let header = bytes
            .get(offset..offset + 27)
            .context("truncated Ogg page header")?;
        if &header[..4] != b"OggS" || header[4] != 0 || header[5] & !7 != 0 || ended {
            bail!("invalid or chained Ogg stream");
        }
        if (header[5] & 1 != 0) != continued {
            bail!("discontinuous Ogg packet continuation");
        }
        let serial = u32::from_le_bytes(header[14..18].try_into()?);
        let number = u32::from_le_bytes(header[18..22].try_into()?);
        if stream.is_none() {
            if header[5] & 2 == 0 || header[5] & 1 != 0 {
                bail!("Ogg stream lacks a valid first page");
            }
            stream = Some(serial);
            sequence = number;
        } else if stream != Some(serial) || header[5] & 2 != 0 {
            bail!("multiple Ogg streams are unsupported");
        }
        if number != sequence {
            bail!("discontinuous Ogg page sequence");
        }
        sequence = sequence.wrapping_add(1);
        let table_end = offset + 27 + usize::from(header[26]);
        let table = bytes
            .get(offset + 27..table_end)
            .context("truncated Ogg segment table")?;
        let payload: usize = table.iter().map(|value| usize::from(*value)).sum();
        let end = table_end + payload;
        let page = bytes
            .get(offset..end)
            .context("truncated Ogg page payload")?;
        let expected = u32::from_le_bytes(header[22..26].try_into()?);
        let crc = page_crc(page);
        if crc != expected {
            bail!("Ogg page checksum mismatch");
        }
        if let Some(last) = table.last() {
            continued = *last == 255;
        }
        ended = header[5] & 4 != 0;
        if ended && continued {
            bail!("unfinished final Ogg packet");
        }
        offset = end;
    }
    if !ended {
        bail!("Ogg stream has no complete end page");
    }
    Ok(())
}

fn check_decoded_capacity(used: usize, incoming: usize) -> Result<()> {
    if incoming > MAX_PCM_SAMPLES.saturating_sub(used) {
        bail!("decoded sound pack exceeds 256 MiB");
    }
    Ok(())
}

#[cfg(all(test, target_os = "windows"))]
#[test]
fn bounded_loader_honors_cancellation_on_valid_input() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/eg-oreo");
    SoundPack::load_bounded(&dir, &|| false).unwrap();
    let error = SoundPack::load_bounded(&dir, &|| true).err().unwrap();
    assert!(
        format!("{error:#}").contains("preparation cancelled"),
        "{error:#}"
    );
}

#[cfg(test)]
#[test]
fn decoded_limit_includes_the_last_packet_capacity() {
    assert!(check_decoded_capacity(MAX_PCM_SAMPLES, 0).is_ok());
    assert!(check_decoded_capacity(1, usize::MAX).is_err());
    assert!(check_decoded_capacity(MAX_PCM_SAMPLES - 1024, 1024).is_ok());
    assert!(check_decoded_capacity(MAX_PCM_SAMPLES - 1023, 1024).is_err());
}

fn decode(bytes: Vec<u8>, cancelled: &impl Fn() -> bool) -> Result<(Vec<i16>, u16, u32)> {
    check(cancelled)?;
    let source = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("ogg");
    let probed = symphonia::default::get_probe().format(
        &hint,
        source,
        &FormatOptions::default(),
        &MetadataOptions::default(),
    )?;
    let mut format = probed.format;
    if format.tracks().len() != 1 {
        bail!("sound pack must contain one Vorbis track");
    }
    let track = format
        .default_track()
        .context("sound pack has no default track")?;
    let id = track.id;
    let params = track.codec_params.clone();
    if params.codec != CODEC_TYPE_VORBIS {
        #[cfg(target_os = "windows")]
        bail!("Windows sound packs require Ogg Vorbis");
        #[cfg(not(target_os = "windows"))]
        bail!("sound packs require Ogg Vorbis");
    }
    let rate = params
        .sample_rate
        .context("sound pack has no sample rate")?;
    let channels = params
        .channels
        .context("sound pack has no channel layout")?
        .count() as u16;
    if !(8000..=192000).contains(&rate) || !(1..=2).contains(&channels) {
        bail!("sound pack requires mono/stereo PCM at 8 to 192 kHz");
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    check_vorbis_setup(
        params
            .extra_data
            .as_deref()
            .context("missing Vorbis headers")?,
    )?;
    let mut decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;
    let mut samples = Vec::new();
    #[cfg(feature = "pack-prototype")]
    let mut scratch: Option<SampleBuffer<i16>> = None;
    loop {
        check(cancelled)?;
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                break
            }
            Err(error) => return Err(error.into()),
        };
        if packet.track_id() != id {
            bail!("unexpected sound-pack track");
        }
        let decoded = decoder.decode(&packet)?;
        if decoded.spec().rate != rate || decoded.spec().channels.count() != usize::from(channels) {
            bail!("sound-pack audio format changed during decoding");
        }
        let capacity = decoded
            .capacity()
            .checked_mul(usize::from(channels))
            .context("PCM capacity overflow")?;
        check_decoded_capacity(samples.len(), capacity)?;
        #[cfg(feature = "pack-prototype")]
        let buffer = {
            if scratch.as_ref().is_none_or(|b| b.capacity() < capacity) {
                scratch = Some(SampleBuffer::new(
                    decoded.capacity() as u64,
                    *decoded.spec(),
                ));
            }
            scratch.as_mut().unwrap()
        };
        #[cfg(not(feature = "pack-prototype"))]
        let mut buffer = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
        buffer.copy_interleaved_ref(decoded);
        let required = samples.len() + buffer.samples().len();
        if required > samples.capacity() {
            let capacity = samples
                .capacity()
                .saturating_mul(2)
                .max(required)
                .min(MAX_PCM_SAMPLES);
            samples.try_reserve_exact(capacity - samples.len())?;
        }
        samples.extend_from_slice(buffer.samples());
    }
    if samples.is_empty() {
        bail!("sound pack contains no decoded audio");
    }
    check(cancelled)?;
    Ok((samples, channels, rate))
}

#[cfg(any(not(feature = "pack-prototype"), test))]
fn reference_crc(page: &[u8]) -> u32 {
    let mut crc = 0u32;
    for (index, byte) in page.iter().enumerate() {
        crc ^= u32::from(if (22..26).contains(&index) { 0 } else { *byte }) << 24;
        for _ in 0..8 {
            crc = (crc << 1)
                ^ if crc & 0x8000_0000 != 0 {
                    0x04c1_1db7
                } else {
                    0
                };
        }
    }

    crc
}

#[cfg(not(feature = "pack-prototype"))]
use reference_crc as page_crc;

#[cfg(feature = "pack-prototype")]
fn page_crc(page: &[u8]) -> u32 {
    use symphonia::core::{checksum::Crc32, io::Monitor};
    // Ogg computes the checksum with the stored checksum field zeroed.
    let mut crc = Crc32::new(0);
    crc.process_buf_bytes(&page[..22]);
    crc.process_buf_bytes(&[0; 4]);
    crc.process_buf_bytes(&page[26..]);
    crc.crc()
}

#[cfg(all(feature = "pack-prototype", test))]
#[test]
fn checksum_parity() {
    let data = std::fs::read("sounds/cherrymx-black-abs/sound.ogg").unwrap();
    for n in (27..100).chain([255, 4096, 65307]) {
        assert_eq!(reference_crc(&data[..n]), page_crc(&data[..n]));
    }
    let mut corrupt = data;
    *corrupt.last_mut().unwrap() ^= 1;
    let err = validate_ogg(&corrupt, &|| false).unwrap_err();
    assert!(err.to_string().contains("checksum mismatch"));
}
