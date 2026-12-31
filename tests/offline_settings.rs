#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs::{self, File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        let path = PathBuf::from("/tmp").join(format!(
            "ko-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let home = Self(path);
        fs::create_dir_all(home.config().join("sounds/new-pack")).unwrap();
        fs::create_dir_all(home.runtime()).unwrap();
        fs::set_permissions(home.runtime(), fs::Permissions::from_mode(0o700)).unwrap();
        home
    }
    fn config(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.0.join("Library/Application Support/klicky")
        } else {
            self.0.join("config/klicky")
        }
    }
    fn runtime(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.config().join("run")
        } else {
            self.0.join("runtime/klicky")
        }
    }
    fn command(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_klicky"))
            .args(arguments)
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_RUNTIME_DIR", self.0.join("runtime"))
            .env("KLICKY_SYSTEM_SOUNDS_DIR", self.0.join("system-sounds"))
            .output()
            .unwrap()
    }
    fn hold_owner(&self) -> File {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.runtime().join("klicky.lock"))
            .unwrap();
        assert_eq!(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) }, 0);
        file
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn all_offline_writers_respect_the_owner_lock() {
    let home = Home::new();
    let path = home.config().join("config.toml");
    let original = "sound_pack = 'saved'\nvolume = 0.5\n[updates]\nautomatic = false\n";
    fs::write(&path, original).unwrap();
    let owner = home.hold_owner();
    for args in [
        vec!["volume", "0.2"],
        vec!["switch", "new-pack"],
        vec!["audio", "follow-default"],
    ] {
        let result = home.command(&args);
        assert!(!result.status.success(), "{args:?}: {result:?}");
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
    drop(owner);
    assert!(home.command(&["volume", "0.2"]).status.success());
    assert!(home.command(&["switch", "new-pack"]).status.success());
    assert!(home.command(&["audio", "follow-default"]).status.success());
    let saved: toml::Value = toml::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(saved["volume"].as_float(), Some(0.2));
    assert_eq!(saved["sound_pack"].as_str(), Some("new-pack"));
    assert_eq!(saved["updates"]["automatic"].as_bool(), Some(false));
}

#[test]
fn read_only_query_does_not_publish_defaults_while_another_writer_owns_settings() {
    let home = Home::new();
    let owner = home.hold_owner();
    let result = home.command(&["list"]);
    assert!(result.status.success(), "{result:?}");
    assert!(!home.config().join("config.toml").exists());
    drop(owner);
    assert!(home.command(&["volume", "0.2"]).status.success());
    let saved: toml::Value =
        toml::from_str(&fs::read_to_string(home.config().join("config.toml")).unwrap()).unwrap();
    assert_eq!(saved["volume"].as_float(), Some(0.2));
}
