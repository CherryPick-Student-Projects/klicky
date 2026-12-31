#![cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Command;

fn paths() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_klicky"));
    cmd.arg("paths").env_remove("KLICKY_SYSTEM_SOUNDS_DIR");
    cmd
}

#[test]
fn reports_only_data_locations_without_creating_missing_roots() {
    let home = std::env::temp_dir().join(format!("klicky-paths-{}", std::process::id()));
    assert!(!home.exists());
    let bundle = home.join("Mój pack");
    let mut cmd = paths();
    cmd.env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_RUNTIME_DIR", home.join("runtime"))
        .env("KLICKY_SYSTEM_SOUNDS_DIR", &bundle);

    #[cfg(target_os = "linux")]
    let root = home.join("config/klicky");
    #[cfg(target_os = "macos")]
    let root = home.join("Library/Application Support/klicky");
    #[cfg(target_os = "windows")]
    let root = klicky::windows::Paths::discover()
        .unwrap()
        .data_dir()
        .to_owned();

    let text = cmd.output().unwrap();
    assert!(text.status.success(), "{text:?}");
    let text = String::from_utf8(text.stdout).unwrap();
    assert!(text.contains(&root.join("config.toml").display().to_string()));
    assert!(text.contains(&bundle.display().to_string()));

    let output = cmd.arg("--json").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({
            "schema_version": 1,
            "config_file": root.join("config.toml"),
            "user_sounds_dir": root.join("sounds"),
            "bundled_sounds_dirs": [bundle],
            "package_private_root": null,
            "legacy_roots": [],
        })
    );
    assert!(!home.exists());
}

#[test]
fn default_bundle_matches_platform_lookup() {
    let output = paths().arg("--json").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let roots: Vec<PathBuf> =
        serde_json::from_value(report["bundled_sounds_dirs"].clone()).unwrap();
    #[cfg(target_os = "linux")]
    assert_eq!(roots, [PathBuf::from("/usr/share/klicky/sounds")]);
    #[cfg(target_os = "macos")]
    assert!(roots.is_empty());
    #[cfg(target_os = "windows")]
    assert_eq!(
        roots,
        [PathBuf::from(env!("CARGO_BIN_EXE_klicky"))
            .canonicalize()
            .unwrap()
            .parent()
            .unwrap()
            .join("sounds")]
    );
}

#[test]
fn invalid_root_never_prints_partial_json() {
    #[cfg(unix)]
    let invalid = {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![b'/', 0xff])
    };
    #[cfg(windows)]
    let invalid = "relative";
    let output = paths()
        .arg("--json")
        .env("KLICKY_SYSTEM_SOUNDS_DIR", invalid)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}
