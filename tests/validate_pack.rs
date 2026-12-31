#![cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A pack directory whose name has spaces and non-ASCII text, plus an empty profile folder.
/// Klicky resolves its folders through Windows known-folder APIs, which ignore these
/// variables, so the empty-profile check is a guard rather than proof; the code path
/// itself never calls path discovery.
struct Fixture {
    root: PathBuf,
    pack: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "klicky-validate-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let pack = root.join("packs").join("Mój pack ♪");
        fs::create_dir_all(&pack).unwrap();
        fs::create_dir_all(root.join("home")).unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/cherrymx-black-abs");
        for file in ["config.json", "sound.ogg"] {
            fs::copy(source.join(file), pack.join(file)).unwrap();
        }
        Self { root, pack }
    }

    fn validate(&self, directory: &Path) -> Output {
        self.validate_with(directory, &[])
    }

    fn validate_with(&self, directory: &Path, flags: &[&str]) -> Output {
        let home = self.root.join("home");
        Command::new(env!("CARGO_BIN_EXE_klicky"))
            .arg("validate-pack")
            .args(flags)
            .arg(directory)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_RUNTIME_DIR", home.join("runtime"))
            .env("USERPROFILE", &home)
            .env("APPDATA", home.join("Roaming"))
            .env("LOCALAPPDATA", home.join("Local"))
            .output()
            .unwrap()
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn bounded(&self, directory: &Path, error: Option<&str>) -> String {
        let out = self.validate_with(directory, &["--bounded"]);
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8(out.stdout).unwrap();
        if let Some(reason) = error {
            assert!(!out.status.success() && stdout.is_empty(), "{stdout}");
            assert!(stderr.contains(reason), "expected {reason:?} in {stderr}");
        } else {
            assert!(out.status.success() && stderr.is_empty(), "{stderr}");
            assert!(stdout.starts_with("Bounded check passed:"), "{stdout}");
        }
        stdout
    }

    /// Every file of the pack, so success and failure can be shown not to modify it.
    fn snapshot(&self) -> Vec<(String, Vec<u8>)> {
        let mut files: Vec<_> = fs::read_dir(&self.pack)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                (
                    path.file_name().unwrap().to_string_lossy().into_owned(),
                    fs::read(&path).unwrap(),
                )
            })
            .collect();
        files.sort();
        files
    }

    /// Asserts the run left the pack unchanged and created nothing in the isolated profile.
    fn rejected(&self, directory: &Path, expected: &str) {
        let before = self.snapshot();
        let output = self.validate(directory);
        let text = String::from_utf8_lossy(&output.stderr).to_string();
        assert!(!output.status.success(), "accepted an invalid pack");
        assert!(
            text.contains(expected),
            "stderr {text:?} does not contain {expected:?}"
        );
        assert!(
            output.stdout.is_empty(),
            "printed a success line for an invalid pack"
        );
        self.untouched(&before);
    }

    fn untouched(&self, before: &[(String, Vec<u8>)]) {
        assert_eq!(&self.snapshot(), before);
        assert_eq!(fs::read_dir(self.root.join("home")).unwrap().count(), 0);
    }

    fn write_config(&self, json: &str) {
        fs::write(self.pack.join("config.json"), json).unwrap();
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_valid_pack_in_a_spaced_unicode_path_is_accepted_without_side_effects() {
    let fixture = Fixture::new();
    let before = fixture.snapshot();
    let output = fixture.validate(&fixture.pack);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("Sound pack is valid"), "{text}");
    assert!(output.stderr.is_empty());
    fixture.untouched(&before);
}

#[test]
fn a_missing_or_non_directory_path_is_rejected() {
    let fixture = Fixture::new();
    fixture.rejected(&fixture.root.join("absent"), "is not a directory");
    fixture.rejected(&fixture.pack.join("config.json"), "is not a directory");
}

#[test]
fn missing_and_malformed_files_are_rejected() {
    let fixture = Fixture::new();
    fixture.write_config("{not json");
    fixture.rejected(&fixture.pack, "is not valid");
    fixture.write_config(r#"{"defines":{"A":[0,10]}}"#);
    fs::write(fixture.pack.join("sound.ogg"), b"not an ogg stream").unwrap();
    fixture.rejected(&fixture.pack, "is not valid");
    fs::remove_file(fixture.pack.join("sound.ogg")).unwrap();
    fixture.rejected(&fixture.pack, "sound.ogg");
    fs::remove_file(fixture.pack.join("config.json")).unwrap();
    fixture.rejected(&fixture.pack, "config.json");
}

#[cfg(target_os = "windows")]
#[test]
fn existing_bounds_still_reject() {
    let fixture = Fixture::new();
    fixture.write_config(r#"{"defines":{}}"#);
    fixture.rejected(&fixture.pack, "between 1 and 512 keys");
    let many: Vec<String> = (0..513).map(|i| format!(r#""K{i}":[0,10]"#)).collect();
    fixture.write_config(&format!("{{\"defines\":{{{}}}}}", many.join(",")));
    fixture.rejected(&fixture.pack, "between 1 and 512 keys");
    fixture.write_config(&format!(r#"{{"defines":{{"{}":[0,10]}}}}"#, "k".repeat(65)));
    fixture.rejected(&fixture.pack, "1 to 64 bytes");
    fixture.write_config(r#"{"defines":{"A":[4000000000,10]}}"#);
    fixture.rejected(&fixture.pack, "out-of-range");
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn unix_validation_preserves_legacy_slice_ranges() {
    let fixture = Fixture::new();
    fixture
        .write_config(r#"{"defines":{"KeyA":[0,4000000000],"KeyB":[0,0],"KeyC":[4000000000,10]}}"#);
    let before = fixture.snapshot();
    let output = fixture.validate(&fixture.pack);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    fixture.untouched(&before);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn bounded_check_counts_clipped_aliases_and_reports_errors_in_key_order() {
    let fixture = Fixture::new();
    fixture.write_config(r#"{"defines":{"B":[0,999999],"A":[0,999999]}}"#);
    let before = fixture.snapshot();
    let pack = klicky::SoundPack::load(&fixture.pack).unwrap();
    let bytes = pack.samples["A"].len() * size_of::<i16>();
    assert!(bytes > 0);
    assert_eq!(
        fixture.bounded(&fixture.pack, None).trim(),
        format!(
            "Bounded check passed: 2 keys, {bytes} decoded PCM bytes, {} prepared PCM bytes",
            2 * bytes
        )
    );
    fixture.untouched(&before);

    // Adding one more alias must fail even though the player could share its storage.
    let fits = 256 * 1024 * 1024 / bytes;
    assert!((1..512).contains(&fits));
    let mut entries: Vec<_> = (0..fits).map(|i| format!(r#""K{i}":[0,999999]"#)).collect();
    fixture.write_config(&format!(r#"{{"defines":{{{}}}}}"#, entries.join(",")));
    assert!(fixture
        .bounded(&fixture.pack, None)
        .contains(&format!("{} prepared PCM bytes", fits * bytes)));
    entries.push(r#""extra":[0,999999]"#.to_owned());
    fixture.write_config(&format!(r#"{{"defines":{{{}}}}}"#, entries.join(",")));
    let before = fixture.snapshot();
    fixture.bounded(&fixture.pack, Some("prepared PCM budget exceeded"));
    fixture.untouched(&before);

    fixture.write_config(r#"{"defines":{"Z":[0,0],"A":[999999,1]}}"#);
    let before = fixture.snapshot();
    fixture.bounded(
        &fixture.pack,
        Some(r#"empty or out-of-range sample for "A""#),
    );
    fixture.untouched(&before);
}

#[test]
fn offline_file_limits_are_inclusive() {
    let fixture = Fixture::new();
    let mut config = br#"{"defines":{"A":[0,10]}}"#.to_vec();
    config.resize(1024 * 1024, b' ');
    let path = fixture.pack.join("config.json");
    fs::write(&path, &config).unwrap();
    let output = fixture.validate(&fixture.pack);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    #[cfg(feature = "pack-prototype")]
    klicky::SoundPack::load_budgeted(&fixture.pack, &|| false).unwrap();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fixture.bounded(&fixture.pack, None);
    config.push(b' ');
    fs::write(&path, config).unwrap();
    assert!(klicky::SoundPack::load(&fixture.pack).is_ok());
    #[cfg(feature = "pack-prototype")]
    let rejects = |reason: &str| {
        let err = klicky::SoundPack::load_budgeted(&fixture.pack, &|| false)
            .err()
            .unwrap();
        assert!(format!("{err:#}").contains(reason), "{err:#}");
    };
    #[cfg(feature = "pack-prototype")]
    rejects("1048576-byte sound-pack limit");
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fixture.bounded(&fixture.pack, Some("1048576-byte sound-pack limit"));
    let limit_kind = if cfg!(windows) {
        "sound-pack"
    } else {
        "validation"
    };
    fixture.rejected(&fixture.pack, &format!("1048576-byte {limit_kind} limit"));

    fixture.write_config(r#"{"defines":{"A":[0,10]}}"#);
    // A zero-filled file exactly at the limit must reach format checking.
    // The extra byte must instead fail at the input budget.
    let audio = fixture.pack.join("sound.ogg");
    fs::File::create(&audio)
        .unwrap()
        .set_len(32 * 1024 * 1024)
        .unwrap();
    let format_error = if cfg!(windows) {
        "invalid or chained Ogg stream"
    } else {
        "no suitable format reader found"
    };
    fixture.rejected(&fixture.pack, format_error);
    #[cfg(feature = "pack-prototype")]
    rejects("invalid or chained Ogg stream");
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fixture.bounded(&fixture.pack, Some("invalid or chained Ogg stream"));
    fs::OpenOptions::new()
        .write(true)
        .open(&audio)
        .unwrap()
        .set_len(32 * 1024 * 1024 + 1)
        .unwrap();
    fixture.rejected(&fixture.pack, &format!("33554432-byte {limit_kind} limit"));
    #[cfg(feature = "pack-prototype")]
    rejects("33554432-byte sound-pack limit");
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fixture.bounded(&fixture.pack, Some("33554432-byte sound-pack limit"));
}

#[cfg(feature = "pack-prototype")]
#[test]
fn budgeted_playback_preserves_bundled_and_example_pcm() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bundled = fs::read_dir(root.join("sounds"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir());
    for dir in bundled.chain([root.join("examples/sound-packs/retro-pulse")]) {
        let regular = klicky::SoundPack::load(&dir).unwrap();
        let candidate = klicky::SoundPack::load_budgeted(&dir, &|| false)
            .unwrap_or_else(|err| panic!("{}: {err:#}", dir.display()));
        assert_eq!(candidate.channels, regular.channels, "{}", dir.display());
        assert_eq!(
            candidate.sample_rate,
            regular.sample_rate,
            "{}",
            dir.display()
        );
        assert!(candidate.samples == regular.samples, "{}", dir.display());
    }
}

#[cfg(feature = "pack-prototype")]
#[test]
fn budgeted_playback_rejects_a_second_complete_ogg_stream() {
    let fixture = Fixture::new();
    fixture.write_config(r#"{"defines":{"A":[0,10]}}"#);
    let audio = fixture.pack.join("sound.ogg");
    let mut first = fs::read(&audio).unwrap();
    let second =
        fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds/eg-oreo/sound.ogg")).unwrap();
    assert_ne!(
        first[14..18],
        second[14..18],
        "expected distinct Ogg serials"
    );
    let load = || klicky::SoundPack::load_budgeted(&fixture.pack, &|| false);
    load().unwrap();
    fs::write(&audio, &second).unwrap();
    load().unwrap();

    first.extend_from_slice(&second);
    fs::write(&audio, first).unwrap();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fixture.bounded(&fixture.pack, Some("invalid or chained Ogg stream"));
    let err = load().err().expect("accepted a chained Ogg stream");
    assert!(
        format!("{err:#}").contains("invalid or chained Ogg stream"),
        "{err:#}"
    );
}

#[test]
fn shipped_packs_load_and_validate_offline() {
    let fixture = Fixture::new();
    let mut count = 0;
    for entry in fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("sounds")).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        klicky::SoundPack::load(&dir).unwrap_or_else(|err| panic!("{}: {err:#}", dir.display()));
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        fixture.bounded(&dir, None);
        let output = fixture.validate(&dir);
        assert!(
            output.status.success(),
            "{}: {}",
            dir.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        count += 1;
    }
    assert!(count > 0);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn unix_validation_rejects_non_regular_input() {
    let fixture = Fixture::new();
    let audio = fixture.pack.join("sound.ogg");
    fs::remove_file(&audio).unwrap();
    fs::create_dir(&audio).unwrap();
    let output = fixture.validate(&fixture.pack);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("is not a regular file"));
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read_dir(fixture.root.join("home")).unwrap().count(), 0);

    fs::remove_dir(&audio).unwrap();
    std::os::unix::fs::symlink(fixture.pack.join("config.json"), &audio).unwrap();
    fixture.bounded(&fixture.pack, Some("input is not a regular file"));
    let output = fixture.validate(&fixture.pack);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("is not a regular file"));
    assert!(output.stdout.is_empty());
    assert_eq!(fs::read_dir(fixture.root.join("home")).unwrap().count(), 0);
    assert!(audio.symlink_metadata().unwrap().is_symlink());
    #[cfg(feature = "pack-prototype")]
    {
        let err = klicky::SoundPack::load_budgeted(&fixture.pack, &|| false)
            .err()
            .expect("a symlink must be rejected before decoding");
        assert!(
            format!("{err:#}").contains("input is not a regular file"),
            "{err:#}"
        );
    }
}

// Characterize current behavior for #415. Acceptance here does not imply that
// incomplete recordings or empty slices are supported authoring formats.
#[test]
fn playback_and_offline_pack_compatibility() {
    let fixture = Fixture::new();
    let audio = fixture.pack.join("sound.ogg");
    let original = fs::read(&audio).unwrap();
    let check = |case: &str, windows_error: Option<&str>| {
        let before = fixture.snapshot();
        let pack = klicky::SoundPack::load(&fixture.pack)
            .unwrap_or_else(|err| panic!("{case}: regular loader: {err:#}"));
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        fixture.bounded(&fixture.pack, windows_error);
        #[cfg(feature = "pack-prototype")]
        match (
            klicky::SoundPack::load_budgeted(&fixture.pack, &|| false),
            windows_error,
        ) {
            (Ok(candidate), None) => assert!(candidate.samples == pack.samples, "{case}"),
            (Err(err), Some(reason)) => {
                assert!(format!("{err:#}").contains(reason), "{case}: {err:#}")
            }
            (Err(err), None) => panic!("{case}: {err:#}"),
            (Ok(_), Some(_)) => panic!("unexpected acceptance: {case}"),
        }
        if let (true, Some(error)) = (cfg!(windows), windows_error) {
            fixture.rejected(&fixture.pack, error);
        } else {
            let output = fixture.validate(&fixture.pack);
            assert!(
                output.status.success(),
                "{case}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(output.stderr.is_empty());
            assert!(String::from_utf8_lossy(&output.stdout).contains("Sound pack is valid"));
        }
        fixture.untouched(&before);
        pack
    };

    let valid = r#"{"defines":{"A":[0,10]}}"#;
    fixture.write_config(valid);
    assert!(!check("control", None).samples["A"].is_empty());

    // Walk the bundled stream by its lacing tables. A capture pattern can also
    // occur inside a payload, so a reverse byte search is ambiguous.
    let mut last = 0;
    loop {
        assert_eq!(&original[last..last + 4], b"OggS");
        let table_end = last + 27 + usize::from(original[last + 26]);
        let end = table_end
            + original[last + 27..table_end]
                .iter()
                .map(|&n| usize::from(n))
                .sum::<usize>();
        if end == original.len() {
            assert_ne!(original[last + 5] & 4, 0);
            break;
        }
        last = end;
    }
    fs::write(&audio, &original[..last]).unwrap();
    check("missing final page", Some("no complete end page"));
    fs::write(&audio, &original[..original.len() - 1]).unwrap();
    check("partial final page", Some("truncated Ogg page payload"));

    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/media/trim-click-example.wav"),
        &audio,
    )
    .unwrap();
    assert!(!check("renamed WAV", Some("invalid or chained Ogg stream")).samples["A"].is_empty());
    fs::write(&audio, original).unwrap();
    fixture.write_config(r#"{"defines":{}}"#);
    assert!(check("empty map", Some("between 1 and 512 keys"))
        .samples
        .is_empty());
    fixture.write_config(r#"{"defines":{"A":[0,0]}}"#);
    assert!(check("empty slice", Some("empty or out-of-range")).samples["A"].is_empty());

    // The Windows name limit counts UTF-8 bytes, not characters.
    let key = "é".repeat(32);
    fixture.write_config(&format!(r#"{{"defines":{{"{key}":[0,1]}}}}"#));
    assert!(check("64-byte key", None).samples.contains_key(&key));
    fixture.write_config(&format!(r#"{{"defines":{{"{key}x":[0,1]}}}}"#));
    assert!(check("65-byte key", Some("1 to 64 bytes"))
        .samples
        .contains_key(&format!("{key}x")));
    fixture.write_config(r#"{"defines":{"":[0,1]}}"#);
    assert!(check("empty key", Some("1 to 64 bytes"))
        .samples
        .contains_key(""));

    fixture.write_config(r#"{"defines":{"A":[1,4000000000]}}"#);
    assert!(!check("clipped end", None).samples["A"].is_empty());
    fixture.write_config(r#"{"defines":{"A":[4000000000,1]}}"#);
    assert!(check("outside", Some("empty or out-of-range"))
        .samples
        .is_empty());

    let mut entries: Vec<_> = (0..512).map(|i| format!(r#""K{i}":[0,1]"#)).collect();
    fixture.write_config(&format!("{{\"defines\":{{{}}}}}", entries.join(",")));
    assert_eq!(check("512 keys", None).samples.len(), 512);
    entries.push(r#""extra":[0,1]"#.to_owned());
    fixture.write_config(&format!("{{\"defines\":{{{}}}}}", entries.join(",")));
    assert_eq!(
        check("513 keys", Some("between 1 and 512 keys"))
            .samples
            .len(),
        513
    );
}
