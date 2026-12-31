use std::process::Command;

fn cli() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_klicky"));
    cmd.arg("quiet");
    cmd
}

#[test]
fn quiet_help_and_invalid_minutes_do_not_contact_the_engine() {
    let help = cli().arg("--help").output().unwrap();
    assert!(help.status.success());
    let text = String::from_utf8(help.stdout).unwrap();
    for action in ["status", "toggle-pause", "snooze", "cancel-snooze"] {
        assert!(text.contains(action));
    }
    for minutes in ["0", "1441", "-1", "1.5", "18446744073709551616"] {
        let out = cli().args(["snooze", minutes]).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    use serde_json::{json, Value};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use std::time::{Duration, Instant};
    use std::{fs, thread};

    struct TestHome(std::path::PathBuf);

    impl TestHome {
        fn new() -> Self {
            use std::os::unix::fs::DirBuilderExt;

            // Keep the socket path short even with the macOS config suffix.
            let mut attempt = 0;
            loop {
                let path =
                    std::path::PathBuf::from(format!("/tmp/kq-{}-{attempt}", std::process::id()));
                match fs::DirBuilder::new().mode(0o700).create(&path) {
                    Ok(()) => return Self(path),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => attempt += 1,
                    Err(e) => panic!("cannot create quiet test home: {e}"),
                }
            }
        }
    }

    impl Drop for TestHome {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn quiet_roundtrips_and_fails_closed() {
        let home = TestHome::new();
        let dir = if cfg!(target_os = "macos") {
            home.0.join("Library/Application Support/klicky/run")
        } else {
            home.0.join("klicky")
        };
        let run = |args: &[&str]| {
            cli()
                .args(args)
                .env("HOME", &home.0)
                .env("XDG_RUNTIME_DIR", &home.0)
                .env("XDG_CONFIG_HOME", &home.0)
                .output()
                .unwrap()
        };
        let stopped = run(&["status"]);
        assert!(!stopped.status.success() && stopped.stdout.is_empty());
        assert!(!dir.exists());
        fs::create_dir_all(&dir).unwrap();
        let pid = std::process::id();
        fs::write(dir.join("klicky.pid"), pid.to_string()).unwrap();
        let listener = UnixListener::bind(dir.join("klicky.sock")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let exchange = |args: &[&str], reply: Option<Value>| {
            thread::scope(|scope| {
                let child = scope.spawn(|| run(args));
                let end = Instant::now() + Duration::from_secs(5);
                let mut socket = loop {
                    match listener.accept() {
                        Ok((s, _)) => break s,
                        Err(e)
                            if e.kind() == std::io::ErrorKind::WouldBlock
                                && Instant::now() < end =>
                        {
                            thread::sleep(Duration::from_millis(10))
                        }
                        Err(e) => panic!("missing request {args:?}: {e}"),
                    }
                };
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(4)))
                    .unwrap();
                let mut line = String::new();
                BufReader::new(&socket).read_line(&mut line).unwrap();
                let request: Value = serde_json::from_str(&line).unwrap();
                let mut expected = json!({"action":args[0].replace('-',"_")});
                if args.len() == 2 {
                    expected["minutes"] = json!(args[1].parse::<u64>().unwrap());
                }
                assert_eq!(request, json!({"Quiet":{"command":expected}}));
                if let Some(value) = reply {
                    writeln!(socket, "{value}").unwrap();
                }
                let out = child.join().unwrap();
                assert!(listener.accept().is_err(), "unexpected retry");
                out
            })
        };
        for (args, remaining) in [
            (&["status"][..], Some(0)),
            (&["snooze", "1"], Some(500)),
            (&["snooze", "1"], Some(60_000)),
            (&["snooze", "1440"], Some(86_400_000)),
            (&["toggle-pause"], Some(500)),
            (&["cancel-snooze"], None),
        ] {
            let status = json!({
                "schema_version":1,
                "reasons":{"manual_paused":true,"microphone":true,"snoozed":remaining.is_some()},
                "snooze_remaining_ms":remaining
            });
            let out = exchange(args, Some(json!({"pid":pid,"quiet":status})));
            assert!(out.status.success(), "{out:?}");
            assert_eq!(
                serde_json::from_slice::<Value>(&out.stdout).unwrap(),
                status
            );
        }
        for (args, remaining) in [
            (&["snooze", "1"][..], None),
            (&["snooze", "1"], Some(0)),
            (&["snooze", "1"], Some(60_001)),
            (&["cancel-snooze"], Some(500)),
        ] {
            let reply = json!({"pid":pid,"quiet":{
                "schema_version":1,
                "reasons":{"manual_paused":true,"microphone":false,"snoozed":remaining.is_some()},
                "snooze_remaining_ms":remaining
            }});
            let out = exchange(args, Some(reply));
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(String::from_utf8_lossy(&out.stderr).contains("quiet status"));
        }
        for reply in [
            Some(json!({"pid":pid})),
            Some(json!({"pid":pid,"quiet":{}})),
            Some(json!({"pid":pid,"error":"unsupported"})),
            None,
        ] {
            let out = exchange(&["toggle-pause"], reply);
            assert!(!out.status.success() && out.stdout.is_empty());
            assert!(String::from_utf8_lossy(&out.stderr).contains("quiet status"));
        }
    }
}
