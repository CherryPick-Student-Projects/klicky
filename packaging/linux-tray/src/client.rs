use anyhow::{bail, Context, Result};
use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{
    io::AsyncReadExt,
    process::{Child, Command},
    time::timeout,
};

pub struct Client {
    pub binary: PathBuf,
}

// The CLI may launch curl. Cancelling a refresh or quitting the helper must not
// leave that child behind or keep waiting on a descendant's inherited pipe.
struct ProcessGroup {
    pid: libc::pid_t,
    armed: bool,
}

impl ProcessGroup {
    fn kill(&mut self) {
        if self.armed {
            // The CLI leader remains unreaped until after this kill, so its
            // process-group ID cannot be recycled for an unrelated process.
            unsafe { libc::kill(-self.pid, libc::SIGKILL) };
            self.armed = false;
        }
    }
}

impl Drop for ProcessGroup {
    fn drop(&mut self) {
        self.kill();
    }
}

impl Client {
    pub fn open_update_terminal(
        &self,
        terminal: Option<&Path>,
        helper: &Path,
        socket: &Path,
    ) -> Result<Child> {
        let binary = if self.binary.is_relative()
            && self
                .binary
                .parent()
                .is_some_and(|parent| !parent.as_os_str().is_empty())
        {
            std::env::current_dir()
                .context("Cannot resolve the configured Klicky path")?
                .join(&self.binary)
        } else {
            self.binary.clone()
        };
        let spawn = |program: &Path, args: &[&str]| {
            Command::new(program)
                .args(args)
                .arg(helper)
                .arg(crate::update_terminal::CONFIRM_ARG)
                .arg(socket)
                .arg(&binary)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        };
        if let Some(program) = terminal {
            return spawn(program, &[])
                .with_context(|| format!("Cannot open update terminal {}", program.display()));
        }
        open_default_terminal(spawn)
    }

    pub async fn invoke(&self, args: &[String], limit: Duration) -> Result<String> {
        let mut child = Command::new(&self.binary)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()
            .with_context(|| format!("Cannot run {}", self.binary.display()))?;
        let pid = child.id().context("CLI process has no PID")? as libc::pid_t;
        let mut group = ProcessGroup { pid, armed: true };
        let stdout = child.stdout.take().context("CLI stdout is unavailable")?;
        let stderr = child.stderr.take().context("CLI stderr is unavailable")?;
        let operation = async {
            let (_, out, err) = tokio::try_join!(
                async {
                    wait_unreaped(pid).await?;
                    group.kill();
                    Ok::<(), std::io::Error>(())
                },
                bounded_read(stdout),
                bounded_read(stderr)
            )?;
            group.kill();
            let status = child.wait().await?;
            let out = String::from_utf8(out).context("CLI output is not UTF-8")?;
            if !status.success() {
                let err = String::from_utf8_lossy(&err);
                bail!("CLI failed ({}): {}", status, err.trim());
            }
            Ok(out)
        };
        timeout(limit, operation)
            .await
            .context("CLI timed out; refresh to confirm the current state")?
    }
}

fn open_default_terminal(
    mut spawn: impl FnMut(&Path, &[&str]) -> io::Result<Child>,
) -> Result<Child> {
    match spawn(Path::new("xdg-terminal-exec"), &[]) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            spawn(Path::new("x-terminal-emulator"), &["-e"])
                .context("Cannot open update terminal; set KLICKY_TRAY_UPDATE_TERMINAL")
        }
        result => result.context("Cannot open xdg-terminal-exec"),
    }
}

async fn wait_unreaped(pid: libc::pid_t) -> std::io::Result<()> {
    loop {
        // WNOWAIT observes exit without releasing the PID. On cancellation the
        // group guard runs before Child drops and reaps the leader.
        let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                pid as libc::id_t,
                info.as_mut_ptr(),
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if result != 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() != std::io::ErrorKind::Interrupted {
                return Err(error);
            }
        } else if unsafe { info.assume_init().si_pid() } == pid {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn bounded_read(stream: impl tokio::io::AsyncRead + Unpin) -> std::io::Result<Vec<u8>> {
    const MAX: u64 = 64 * 1024;
    let mut bytes = Vec::new();
    stream.take(MAX + 1).read_to_end(&mut bytes).await?;
    if bytes.len() > MAX as usize {
        return Err(std::io::Error::other("CLI output exceeded 64 KiB"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[tokio::test]
    async fn update_terminal_receives_a_path_with_spaces_as_one_argument() -> Result<()> {
        let root = std::env::temp_dir().join(format!("klicky-terminal-{}", std::process::id()));
        std::fs::create_dir(&root)?;
        let result = async {
            let terminal = root.join("fake terminal");
            std::fs::write(
                &terminal,
                "#!/bin/sh\nprintf '%s\\n' \"$#\" \"$@\" > \"${0%/*}/arguments\"\n",
            )?;
            std::fs::set_permissions(&terminal, std::fs::Permissions::from_mode(0o700))?;
            let cli = root.join("klicky with spaces");
            let helper = root.join("tray helper");
            let socket = root.join("terminal.sock");
            let client = Client {
                binary: cli.clone(),
            };
            assert!(client
                .open_update_terminal(Some(&terminal), &helper, &socket)?
                .wait()
                .await?
                .success());
            assert_eq!(
                std::fs::read_to_string(root.join("arguments"))?,
                format!(
                    "4\n{}\n--confirm-update\n{}\n{}\n",
                    helper.display(),
                    socket.display(),
                    cli.display()
                ),
            );
            let error = client
                .open_update_terminal(Some(&root.join("missing emulator")), &helper, &socket)
                .unwrap_err();
            assert!(error.to_string().contains("missing emulator"));
            Ok(())
        }
        .await;
        std::fs::remove_dir_all(root)?;
        result
    }

    #[tokio::test]
    async fn default_terminal_uses_the_debian_fallback_with_dash_e() -> Result<()> {
        let mut calls = Vec::new();
        let mut child = open_default_terminal(|program, args| {
            calls.push((program.to_path_buf(), args.join(" ")));
            if program == Path::new("xdg-terminal-exec") {
                Err(io::ErrorKind::NotFound.into())
            } else {
                Command::new("/bin/true").spawn()
            }
        })?;
        assert!(child.wait().await?.success());
        assert_eq!(
            calls,
            [
                (PathBuf::from("xdg-terminal-exec"), String::new()),
                (PathBuf::from("x-terminal-emulator"), "-e".into())
            ],
        );
        Ok(())
    }

    #[test]
    fn default_terminal_reports_launch_errors() {
        let missing =
            open_default_terminal(|_, _| Err(io::ErrorKind::NotFound.into())).unwrap_err();
        assert!(missing.to_string().contains("KLICKY_TRAY_UPDATE_TERMINAL"));
        let refused = open_default_terminal(|program, _| {
            assert_eq!(program, Path::new("xdg-terminal-exec"));
            Err(io::ErrorKind::PermissionDenied.into())
        })
        .unwrap_err();
        assert!(refused.to_string().contains("xdg-terminal-exec"));
    }

    #[tokio::test]
    async fn exited_cli_does_not_wait_for_descendants_pipe() {
        let client = Client {
            binary: "/bin/sh".into(),
        };
        let output = client
            .invoke(
                &["-c".into(), "sleep 20 >&2 & printf completed".into()],
                Duration::from_secs(2),
            )
            .await
            .unwrap();
        assert_eq!(output, "completed");
    }
}
