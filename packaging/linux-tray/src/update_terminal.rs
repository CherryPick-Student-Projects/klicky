use anyhow::{bail, Context, Result};
use std::{
    fs::{self, DirBuilder},
    io::{self, IsTerminal, Read},
    os::{
        fd::AsRawFd,
        unix::{fs::DirBuilderExt, net::UnixStream, process::CommandExt},
    },
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::UnixListener,
    process::Child,
    time::timeout,
};

const START_TIMEOUT: Duration = Duration::from_secs(15);
pub const CONFIRM_ARG: &str = "--confirm-update";
static NEXT_SESSION: AtomicU64 = AtomicU64::new(0);

pub struct UpdateTerminal {
    listener: UnixListener,
    socket: PathBuf,
}

impl UpdateTerminal {
    pub fn bind() -> Result<Self> {
        let directory = loop {
            let path = std::env::temp_dir().join(format!(
                "klicky-update-{}-{}",
                std::process::id(),
                NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            ));
            match DirBuilder::new().mode(0o700).create(&path) {
                Ok(()) => break path,
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(error).context("Cannot create update terminal socket directory")
                }
            }
        };
        let socket = directory.join("terminal.sock");
        let listener = UnixListener::bind(&socket)
            .inspect_err(|_| {
                let _ = fs::remove_dir(&directory);
            })
            .context("Cannot bind update terminal socket")?;
        Ok(Self { listener, socket })
    }

    pub fn socket(&self) -> &Path {
        &self.socket
    }

    pub async fn track(self, mut launcher: Child) -> Result<()> {
        let mut launcher_exited = false;
        let mut stream = timeout(START_TIMEOUT, async {
            loop {
                tokio::select! {
                    biased;
                    connection = self.listener.accept() => {
                        return connection.map(|(stream, _)| stream).context("Cannot track update terminal");
                    }
                    status = launcher.wait(), if !launcher_exited => {
                        let status = status.context("Cannot wait for update terminal launcher")?;
                        if !status.success() {
                            bail!("Update terminal launcher exited ({status})");
                        }
                        // A terminal server can accept the command and exit before it starts.
                        launcher_exited = true;
                    }
                }
            }
        }).await.context("Update terminal did not start Klicky")??;
        drop(self);
        drop(launcher);
        stream
            .write_u8(1)
            .await
            .context("Cannot start tracked update command")?;
        // The command keeps the connection open until it exits. The terminal launcher
        // can exit earlier, and a terminal with --hold can stay open later.
        let mut byte = [0];
        if stream
            .read(&mut byte)
            .await
            .context("Lost track of update command")?
            != 0
        {
            bail!("Unexpected response from update command");
        }
        Ok(())
    }
}

impl Drop for UpdateTerminal {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.socket);
        if let Some(directory) = self.socket.parent() {
            let _ = fs::remove_dir(directory);
        }
    }
}

pub fn confirm(socket: &Path, cli: &Path) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        bail!("Open the Klicky update in an interactive terminal");
    }
    let mut connection =
        UnixStream::connect(socket).context("The tray is no longer waiting for this update")?;
    connection.set_read_timeout(Some(START_TIMEOUT))?;
    let mut acknowledgement = [0];
    connection
        .read_exact(&mut acknowledgement)
        .context("The tray did not accept this update command")?;
    if acknowledgement != [1] {
        bail!("Unexpected response from the tray");
    }
    // The live CLI process owns this connection after exec. No intermediate
    // supervisor or terminal-launcher process decides the command's lifetime.
    if unsafe { libc::fcntl(connection.as_raw_fd(), libc::F_SETFD, 0) } == -1 {
        return Err(io::Error::last_os_error()).context("Cannot track Klicky update across exec");
    }
    Err(std::process::Command::new(cli).arg("update").exec())
        .with_context(|| format!("Cannot run {}", cli.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UnixStream;
    use tokio::process::Command;

    #[tokio::test]
    async fn detached_launcher_exit_does_not_release_the_update() -> Result<()> {
        let pending = UpdateTerminal::bind()?;
        let socket = pending.socket().to_path_buf();
        let launcher = Command::new("/bin/true").spawn()?;
        let mut tracked = tokio::spawn(pending.track(launcher));
        // The launcher can finish before the terminal server starts the command.
        assert!(timeout(Duration::from_millis(200), &mut tracked)
            .await
            .is_err());
        let mut command = UnixStream::connect(socket).await?;
        assert_eq!(
            timeout(Duration::from_secs(2), command.read_u8()).await??,
            1
        );
        assert!(timeout(Duration::from_millis(100), &mut tracked)
            .await
            .is_err());
        drop(command);
        timeout(Duration::from_secs(2), tracked).await???;
        Ok(())
    }

    #[tokio::test]
    async fn failed_launcher_without_a_command_is_reported() -> Result<()> {
        let confirmation = UpdateTerminal::bind()?;
        let launcher = Command::new("/bin/sh").args(["-c", "exit 7"]).spawn()?;
        let error = timeout(Duration::from_secs(2), confirmation.track(launcher))
            .await?
            .unwrap_err();
        assert!(error.to_string().contains("exit status: 7"), "{error}");
        Ok(())
    }
}
