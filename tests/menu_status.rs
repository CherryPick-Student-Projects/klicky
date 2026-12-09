#![cfg(any(target_os = "linux", target_os = "macos"))]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Home(PathBuf);
impl Home {
    fn new() -> Self {
        let root = PathBuf::from("/tmp").join(format!(
            "km-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("bin")).unwrap();
        let systemctl = root.join("bin/systemctl");
        fs::write(&systemctl, "#!/bin/sh\ncase \"$2\" in is-enabled) exit 1;; list-unit-files) exit 1;; *) exit 99;; esac\n").unwrap();
        fs::set_permissions(systemctl, fs::Permissions::from_mode(0o700)).unwrap();
        Self(root)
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
    fn command(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_klicky"))
            .args(args)
            .env("HOME", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .env("XDG_RUNTIME_DIR", self.0.join("runtime"))
            .env("PATH", self.0.join("bin"))
            .env("KLICKY_SYSTEM_SOUNDS_DIR", self.0.join("sounds"))
            .output()
            .unwrap()
    }
    fn json_status(&self) -> serde_json::Value {
        let output = self.command(&["status", "--json"]);
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn missing_daemon_has_structured_offline_preferences_and_pack_list() {
    let home = Home::new();
    fs::create_dir_all(home.0.join("sounds/a pack with spaces")).unwrap();
    let status = home.json_status();
    assert_eq!(status["schema_version"], 1);
    assert_eq!(status["running"], false);
    assert_eq!(status["process_exists"], false);
    assert_eq!(status["paused"], false);
    assert_eq!(status["autostart"], false);
    assert_eq!(status["packs"][0], "a pack with spaces");
}

#[test]
fn live_status_uses_confirmed_playback_instead_of_saved_config() {
    assert_live_status(&Home::new());
}

fn assert_live_status(home: &Home) {
    fs::create_dir_all(home.runtime()).unwrap();
    fs::create_dir_all(home.config()).unwrap();
    fs::write(
        home.config().join("config.toml"),
        "sound_pack = 'saved'\nvolume = 0.1\n",
    )
    .unwrap();
    fs::write(
        home.runtime().join("klicky.pid"),
        std::process::id().to_string(),
    )
    .unwrap();
    let listener = UnixListener::bind(home.runtime().join("klicky.sock")).unwrap();
    let server = thread::spawn(move || {
        for expected in ["Status", "PlaybackStatus"] {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            assert_eq!(line.trim(), format!("\"{expected}\""));
            let playback = if expected == "PlaybackStatus" {
                ",\"playback\":{\"sound_pack\":\"active\",\"volume\":0.73,\"paused\":true}"
            } else {
                ""
            };
            writeln!(stream, "{{\"pid\":{}{playback}}}", std::process::id()).unwrap();
        }
    });
    let status = home.json_status();
    server.join().unwrap();
    assert_eq!(status["autostart"], false);
    assert_eq!(status["running"], true);
    assert_eq!(status["paused"], true);
    assert_eq!(status["sound_pack"], "active");
    assert!((status["volume"].as_f64().unwrap() - 0.73).abs() < 0.00001);
}

fn plain_status_fixture() -> (Home, UnixListener) {
    let home = Home::new();
    fs::create_dir_all(home.runtime()).unwrap();
    fs::create_dir_all(home.config()).unwrap();
    fs::write(
        home.config().join("config.toml"),
        "sound_pack = 'saved'\nvolume = 0.1\n",
    )
    .unwrap();
    fs::write(
        home.runtime().join("klicky.pid"),
        std::process::id().to_string(),
    )
    .unwrap();
    let listener = UnixListener::bind(home.runtime().join("klicky.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    (home, listener)
}

fn accept_status_request(listener: &UnixListener, expected: &str) -> UnixStream {
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "no {expected} request");
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("{error}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(6)))
        .unwrap();
    let mut line = String::new();
    BufReader::new(&mut stream).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), format!("\"{expected}\""));
    stream
}

fn status_has(text: &str, field: &str, value: &str) -> bool {
    text.lines().any(|line| {
        line.trim_start()
            .split_once(':')
            .is_some_and(|(name, actual)| name == field && actual.trim() == value)
    })
}

#[test]
fn plain_status_reports_confirmed_running_and_paused_playback() {
    for (paused, state, volume) in [(false, "running", "0.0"), (true, "paused", "0.04")] {
        let (home, listener) = plain_status_fixture();
        let config = home.config().join("config.toml");
        let before = fs::read(&config).unwrap();
        let server = thread::spawn(move || {
            let pid = std::process::id();
            writeln!(
                accept_status_request(&listener, "Status"),
                "{{\"pid\":{pid}}}"
            )
            .unwrap();
            writeln!(
                accept_status_request(&listener, "PlaybackStatus"),
                "{{\"pid\":{pid},\"playback\":{{\"sound_pack\":\"active\",\"volume\":{volume},\"paused\":{paused}}}}}"
            )
            .unwrap();
        });
        let output = home.command(&["status"]);
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(status_has(&text, "playback", state), "{text}");
        for field in ["running", "process exists", "responsive"] {
            assert!(status_has(&text, field, "yes"), "{text}");
        }
        assert!(status_has(&text, "sound pack", "active"), "{text}");
        assert!(status_has(&text, "volume", volume), "{text}");
        assert!(!text.contains("saved"), "{text}");
        server.join().unwrap();
        assert_eq!(fs::read(config).unwrap(), before);
    }
}

#[test]
fn plain_status_labels_next_start_settings_when_stopped() {
    let home = Home::new();
    fs::create_dir_all(home.config()).unwrap();
    let config = home.config().join("config.toml");
    let settings = b"sound_pack = 'saved'\nvolume = 0.04\n";
    fs::write(&config, settings).unwrap();
    let output = home.command(&["status"]);
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(status_has(&text, "playback", "stopped"), "{text}");
    assert!(
        status_has(&text, "settings", "saved for next start"),
        "{text}"
    );
    assert!(status_has(&text, "sound pack", "saved"), "{text}");
    assert!(status_has(&text, "volume", "0.04"), "{text}");
    assert_eq!(fs::read(config).unwrap(), settings);
    assert!(!home.runtime().exists());
}

#[test]
fn plain_status_does_not_show_saved_settings_after_an_uncertain_health_probe() {
    for disappears in [false, true] {
        let (home, listener) = plain_status_fixture();
        let pid_file = home.runtime().join("klicky.pid");
        let server = thread::spawn(move || {
            let mut stream = accept_status_request(&listener, "Status");
            if disappears {
                fs::remove_file(pid_file).unwrap();
                writeln!(stream, "{{\"pid\":{}}}", std::process::id()).unwrap();
            } else {
                assert_eq!(stream.read(&mut [0]).unwrap(), 0);
            }
        });
        let output = home.command(&["status"]);
        assert!(output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(status_has(&text, "playback", "unknown"), "{text}");
        assert!(status_has(&text, "responsive", "no"), "{text}");
        assert!(
            !text.contains("sound pack:") && !text.contains("volume:"),
            "{text}"
        );
        server.join().unwrap();
    }
}

#[test]
fn plain_status_fails_when_live_playback_cannot_be_confirmed() {
    enum Reply {
        Unsupported,
        Timeout,
        Disappeared,
    }
    for (reply, causes) in [
        (
            Reply::Unsupported,
            &["does not support structured playback status"][..],
        ),
        (
            Reply::Timeout,
            &["IPC response timed out", "IPC timed out"][..],
        ),
        (
            Reply::Disappeared,
            &["playback response does not match the live daemon"][..],
        ),
    ] {
        let (home, listener) = plain_status_fixture();
        let pid_file = home.runtime().join("klicky.pid");
        let server = thread::spawn(move || {
            let pid = std::process::id();
            writeln!(
                accept_status_request(&listener, "Status"),
                "{{\"pid\":{pid}}}"
            )
            .unwrap();
            let mut stream = accept_status_request(&listener, "PlaybackStatus");
            match reply {
                Reply::Timeout => assert_eq!(stream.read(&mut [0]).unwrap(), 0),
                Reply::Unsupported => writeln!(stream, "{{\"pid\":{pid}}}").unwrap(),
                Reply::Disappeared => {
                    fs::remove_file(pid_file).unwrap();
                    writeln!(stream, "{{\"pid\":{pid}}}").unwrap();
                }
            }
        });
        let output = home.command(&["status"]);
        assert!(!output.status.success(), "{output:?}");
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(status_has(&text, "playback", "unknown"), "{text}");
        assert!(
            !text.contains("sound pack:") && !text.contains("volume:"),
            "{text}"
        );
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            causes.iter().any(|cause| stderr.contains(cause)),
            "{stderr}"
        );
        server.join().unwrap();
    }
}

#[test]
fn pause_does_not_start_a_missing_daemon() {
    let home = Home::new();
    assert!(!home.command(&["pause"]).status.success());
    assert!(!home.runtime().join("klicky.pid").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn login_startup_changes_do_not_start_or_stop_the_daemon() {
    let home = Home::new();
    let binary = home.0.join(".local/bin/klicky");
    fs::create_dir_all(binary.parent().unwrap()).unwrap();
    fs::write(&binary, "#!/bin/sh\nexit 99\n").unwrap();
    fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(home
        .command(&["service", "autostart", "enable"])
        .status
        .success());
    assert_eq!(home.json_status()["autostart"], true);
    assert!(!home.runtime().join("klicky.pid").exists());
    assert!(home
        .command(&["service", "autostart", "disable"])
        .status
        .success());
    assert_eq!(home.json_status()["autostart"], false);
    assert!(home.config().join("session.plist").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn live_json_status_does_not_require_systemctl() {
    let home = Home::new();
    fs::remove_file(home.0.join("bin/systemctl")).unwrap();
    assert_live_status(&home);
}

#[cfg(target_os = "linux")]
#[test]
fn json_status_reports_enabled_startup() {
    let home = Home::new();
    fs::write(
        home.0.join("bin/systemctl"),
        "#!/bin/sh\nprintf 'klicky.service enabled enabled\\n'\n",
    )
    .unwrap();
    assert_eq!(home.json_status()["autostart"], true);
}

#[cfg(target_os = "linux")]
#[test]
fn json_status_preserves_service_manager_errors() {
    let home = Home::new();
    let program = home.0.join("bin/systemctl");
    fs::write(
        &program,
        "#!/bin/sh\nprintf 'Failed to connect to bus: Permission denied\\n' >&2\nexit 1\n",
    )
    .unwrap();
    let output = home.command(&["status", "--json"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Permission denied"));

    // A present but non-executable manager must not be mistaken for a missing one.
    fs::set_permissions(program, fs::Permissions::from_mode(0o600)).unwrap();
    let output = home.command(&["status", "--json"]);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("failed to start systemctl"));
}

#[test]
fn switch_accepts_option_like_pack_names_after_terminator() {
    let home = Home::new();
    for pack in ["--help", "-custom"] {
        fs::create_dir_all(home.0.join("sounds").join(pack)).unwrap();
        let output = home.command(&["switch", "--", pack]);
        assert!(output.status.success(), "{output:?}");
        assert_eq!(home.json_status()["sound_pack"], pack);
    }
}
