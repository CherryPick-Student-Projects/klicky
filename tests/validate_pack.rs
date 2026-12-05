#![cfg(target_os = "windows")]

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
        let home = self.root.join("home");
        Command::new(env!("CARGO_BIN_EXE_klicky"))
            .arg("validate-pack")
            .arg(directory)
            .env("USERPROFILE", &home)
            .env("APPDATA", home.join("Roaming"))
            .env("LOCALAPPDATA", home.join("Local"))
            .output()
            .unwrap()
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
