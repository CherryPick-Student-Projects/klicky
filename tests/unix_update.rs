//! Exercise the production EXIT trap without an installed engine or package manager.
#![cfg(unix)]

use std::process::Command;

fn handoff(running: bool, paused: bool, failure: &str, code: i32) -> (String, String) {
    // Only shell builtins and the functions below are available to the updater.
    let script = concat!(
        r#"
PATH=/dev/null
id() { echo 1000; }
launcher() {
    echo "$*"
    test "$*" != "$failure"
}
sudo() {
    echo "$*"
    case "$failure" in
        update) return 42 ;;
        signal) kill -TERM "$$" ;;
    esac
}
"#,
        include_str!("../src/update/unix.sh")
    );
    let output = Command::new("/bin/sh")
        .args(["-c", script, "klicky-update", "apt", "launcher"])
        .arg(if running { "1" } else { "0" })
        .arg(if paused { "1" } else { "0" })
        .env_clear()
        .env("failure", failure)
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(code), "{stderr}");
    (String::from_utf8(output.stdout).unwrap(), stderr)
}

const UPDATE: &str = "service stop\nstop\napt-get update\napt-get install --only-upgrade klicky\n";

#[test]
fn restore_only_the_previous_session() {
    for (running, paused, restore) in [
        (false, false, ""),
        (true, false, "service start\n"),
        (true, true, "service start\npause\n"),
    ] {
        let (trace, error) = handoff(running, paused, "", 0);
        assert_eq!(trace, format!("{UPDATE}{restore}"));
        assert!(error.is_empty(), "{error}");
    }
}

#[test]
fn failed_or_interrupted_update_restores_once_and_preserves_exit_status() {
    for (failure, code) in [("update", 42), ("signal", 143)] {
        let (trace, _) = handoff(true, true, failure, code);
        assert_eq!(
            trace,
            "service stop\nstop\napt-get update\nservice start\npause\n"
        );
    }
}

#[test]
fn failed_restart_and_failed_pause_have_distinct_diagnostics() {
    let (trace, error) = handoff(true, true, "service start", 1);
    assert_eq!(trace, format!("{UPDATE}service start\n"));
    assert!(error.contains("did not restart"), "{error}");

    let (trace, error) = handoff(true, true, "pause", 1);
    assert_eq!(trace, format!("{UPDATE}service start\npause\n"));
    assert!(error.contains("could not restore Pause"), "{error}");
}
