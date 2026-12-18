#![cfg(target_os = "linux")]

use std::fs;
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Waits a bounded time for the CLI to connect. A missing request panics the
/// fixture thread instead of hanging the test suite.
fn accept_request(listener: &UnixListener, expected: &str) -> UnixStream {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < deadline,
                    "fixture did not receive {expected} within 5s"
                );
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("fixture accept failed: {error}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

fn read_request(stream: &UnixStream) -> String {
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    line.trim().to_owned()
}
struct Runtime(PathBuf);
impl Runtime {
    fn new(pid: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "klicky-status-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(root.join("klicky")).unwrap();
        fs::write(root.join("klicky/klicky.pid"), pid).unwrap();
        Self(root)
    }
    fn status(&self) -> String {
        let output = Command::new(env!("CARGO_BIN_EXE_klicky"))
            .arg("status")
            .env("XDG_RUNTIME_DIR", &self.0)
            .env("XDG_CONFIG_HOME", self.0.join("config"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn field<'a>(output: &'a str, name: &str) -> &'a str {
    output
        .lines()
        .find_map(|line| line.trim().strip_prefix(name))
        .unwrap()
        .trim()
}

#[test]
fn unrelated_live_pid_is_not_a_running_daemon() {
    // Our test process is alive but is not Klicky: deterministic PID-reuse proxy.
    let runtime = Runtime::new(&std::process::id().to_string());
    let output = runtime.status();
    assert_eq!(field(&output, "running:"), "no");
    assert_eq!(field(&output, "responsive:"), "no");
    assert_eq!(field(&output, "process exists:"), "yes");
}

#[test]
fn service_status_does_not_tell_menu_a_reused_pid_is_on() {
    let runtime = Runtime::new(&std::process::id().to_string());
    let bin = runtime.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let systemctl = bin.join("systemctl");
    fs::write(&systemctl, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(systemctl, fs::Permissions::from_mode(0o700)).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_klicky"))
        .args(["service", "status"])
        .env("XDG_RUNTIME_DIR", &runtime.0)
        .env("PATH", bin)
        .output()
        .unwrap();
    assert!(output.status.success());
    let output = String::from_utf8(output.stdout).unwrap();
    assert_eq!(field(&output, "autostart:"), "enabled");
    assert!(!output.contains("running: yes"));
    assert_eq!(field(&output, "process exists:"), "yes");
    assert_eq!(field(&output, "responsive:"), "no");
}

#[test]
fn mismatched_response_is_not_daemon_health() {
    let runtime = Runtime::new(&std::process::id().to_string());
    let listener = UnixListener::bind(runtime.0.join("klicky/klicky.sock")).unwrap();
    let server = thread::spawn(move || {
        let mut stream = accept_request(&listener, "Status");
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        assert_eq!(line.trim(), "\"Status\"");
        writeln!(stream, "{{\"pid\":2147483647}}").unwrap();
    });
    let output = runtime.status();
    server.join().unwrap();
    assert_eq!(field(&output, "responsive:"), "no");
    assert_eq!(field(&output, "running:"), "no");
}

#[test]
fn stale_or_invalid_pid_reports_no_process_and_no_daemon() {
    for pid in ["2147483647", "0", "-1", "not a pid"] {
        let runtime = Runtime::new(pid);
        let output = runtime.status();
        assert_eq!(field(&output, "running:"), "no");
        assert_eq!(field(&output, "process exists:"), "no");
        assert_eq!(field(&output, "responsive:"), "no");
    }
}

#[test]
fn matching_reply_requires_the_pid_to_still_be_recorded() {
    for remove_pid in [false, true] {
        let runtime = Runtime::new(&std::process::id().to_string());
        let listener = UnixListener::bind(runtime.0.join("klicky/klicky.sock")).unwrap();
        let pid_file = runtime.0.join("klicky/klicky.pid");
        let server = thread::spawn(move || {
            let mut stream = accept_request(&listener, "Status");
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            assert_eq!(line.trim(), "\"Status\"");
            if remove_pid {
                fs::remove_file(pid_file).unwrap();
            }
            let pid = std::process::id();
            writeln!(stream, "{{\"pid\":{pid}}}").unwrap();
            if !remove_pid {
                let mut stream = accept_request(&listener, "\"PlaybackStatus\"");
                line.clear();
                BufReader::new(&stream).read_line(&mut line).unwrap();
                assert_eq!(line.trim(), "\"PlaybackStatus\"");
                writeln!(
                    stream,
                    "{{\"pid\":{pid},\"playback\":{{\"sound_pack\":\"active\",\"volume\":0.5,\"paused\":false}}}}"
                )
                .unwrap();
            }
        });
        let output = runtime.status();
        assert_eq!(
            field(&output, "playback:"),
            if remove_pid { "unknown" } else { "running" }
        );
        server.join().unwrap();
        assert_eq!(
            field(&output, "responsive:"),
            if remove_pid { "no" } else { "yes" }
        );
        assert_eq!(
            field(&output, "running:"),
            if remove_pid { "no" } else { "yes" }
        );
    }
}

#[test]
fn connected_but_unresponsive_process_is_reported_separately() {
    let runtime = Runtime::new(&std::process::id().to_string());
    let listener = UnixListener::bind(runtime.0.join("klicky/klicky.sock")).unwrap();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let server = thread::spawn(move || {
        let (_stream, _) = listener.accept().unwrap();
        // Keep the connection open until the CLI finishes its bounded probe.
        release_rx.recv().unwrap();
    });
    let output = runtime.status();
    release_tx.send(()).unwrap();
    server.join().unwrap();
    assert_eq!(field(&output, "running:"), "no");
    assert_eq!(field(&output, "responsive:"), "no");
    assert_eq!(field(&output, "process exists:"), "yes");
}

#[test]
fn json_status_uses_live_state_when_saved_config_is_malformed() {
    let runtime = Runtime::new(&std::process::id().to_string());
    let bin = runtime.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let systemctl = bin.join("systemctl");
    fs::write(&systemctl, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(systemctl, fs::Permissions::from_mode(0o700)).unwrap();
    let config_dir = runtime.0.join("config/klicky");
    fs::create_dir_all(&config_dir).unwrap();
    fs::write(config_dir.join("config.toml"), "volume = [").unwrap();

    let listener = UnixListener::bind(runtime.0.join("klicky/klicky.sock")).unwrap();
    let server = thread::spawn(move || {
        let pid = std::process::id();
        for expected in ["\"Status\"", "\"PlaybackStatus\""] {
            let mut stream = accept_request(&listener, expected);
            assert_eq!(read_request(&stream), expected);
            if expected == "\"Status\"" {
                writeln!(stream, "{{\"pid\":{pid}}}").unwrap();
            } else {
                writeln!(
                    stream,
                    "{{\"pid\":{pid},\"playback\":{{\"sound_pack\":\"live-pack\",\"volume\":0.25,\"paused\":true}}}}"
                )
                .unwrap();
            }
        }
    });
    let output = Command::new(env!("CARGO_BIN_EXE_klicky"))
        .args(["status", "--json"])
        .env("XDG_RUNTIME_DIR", &runtime.0)
        .env("XDG_CONFIG_HOME", runtime.0.join("config"))
        .env("PATH", bin)
        .output()
        .unwrap();
    // On failure the fixture may still be waiting for a probe that never came,
    // so check the CLI result before joining it.
    assert!(output.status.success(), "{output:?}");
    server.join().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["running"], true);
    assert_eq!(json["paused"], true);
    assert_eq!(json["sound_pack"], "live-pack");
    assert_eq!(json["volume"], 0.25);
}

#[test]
fn json_status_fails_when_playback_reply_is_invalid_after_live_probe() {
    let runtime = Runtime::new(&std::process::id().to_string());
    let bin = runtime.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let systemctl = bin.join("systemctl");
    fs::write(&systemctl, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(systemctl, fs::Permissions::from_mode(0o700)).unwrap();

    let listener = UnixListener::bind(runtime.0.join("klicky/klicky.sock")).unwrap();
    let server = thread::spawn(move || {
        let pid = std::process::id();
        for expected in ["\"Status\"", "\"PlaybackStatus\""] {
            let mut stream = accept_request(&listener, expected);
            assert_eq!(read_request(&stream), expected);
            if expected == "\"Status\"" {
                writeln!(stream, "{{\"pid\":{pid}}}").unwrap();
            } else {
                // A live daemon answered, but its playback reply is not valid JSON.
                writeln!(stream, "{{\"pid\":{pid},\"playback\":").unwrap();
            }
        }
    });
    let output = Command::new(env!("CARGO_BIN_EXE_klicky"))
        .args(["status", "--json"])
        .env("XDG_RUNTIME_DIR", &runtime.0)
        .env("XDG_CONFIG_HOME", runtime.0.join("config"))
        .env("PATH", bin)
        .output()
        .unwrap();
    // The playback failure must surface as an error, never as saved preferences.
    assert!(!output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    server.join().unwrap();
}
