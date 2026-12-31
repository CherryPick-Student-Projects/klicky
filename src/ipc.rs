use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{self, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::config;

pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    Stop,
    Audio {
        command: crate::audio::AudioCommand,
    },
    Switch {
        pack: String,
    },
    Volume {
        level: f32,
    },
    Status,
    PlaybackStatus,
    Pause,
    Resume,
    Quiet {
        command: crate::quiet::control::Command,
    },
}

pub struct Request {
    pub command: Command,
    stream: UnixStream,
    replies: SyncSender<PendingReply>,
}

struct PendingReply {
    stream: UnixStream,
    bytes: Vec<u8>,
    deadline: Instant,
}

fn response_worker() -> SyncSender<PendingReply> {
    let (sender, receiver) = mpsc::sync_channel::<PendingReply>(8);
    thread::spawn(move || {
        while let Ok(mut reply) = receiver.recv() {
            if let Err(error) = write_message(&mut reply.stream, &reply.bytes, reply.deadline) {
                eprintln!("[klicky] IPC response failed: {error:#}");
            }
        }
    });
    sender
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlaybackState {
    pub sound_pack: String,
    pub volume: f32,
    pub paused: bool,
}

#[derive(Serialize, Deserialize)]
struct Response {
    pid: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    playback: Option<PlaybackState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    audio: Option<crate::audio::AudioStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    outputs: Option<crate::audio::OutputList>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quiet: Option<crate::quiet::control::Status>,
}

impl Request {
    pub fn quiet(&mut self, state: crate::quiet::control::Status) -> Result<()> {
        state.validate()?;
        self.queue_response(Response {
            pid: std::process::id() as i32,
            error: None,
            playback: None,
            audio: None,
            outputs: None,
            quiet: Some(state),
        })
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub fn outputs(&mut self, list: crate::audio::OutputList) -> Result<()> {
        list.validate()?;
        self.queue_response(Response {
            pid: std::process::id() as i32,
            error: None,
            playback: None,
            audio: None,
            outputs: Some(list),
            quiet: None,
        })
    }
    pub fn acknowledge(&mut self) -> Result<()> {
        self.respond(None)
    }

    pub fn reject(&mut self, error: impl Into<String>) -> Result<()> {
        self.respond(Some(error.into()))
    }

    fn respond(&mut self, error: Option<String>) -> Result<()> {
        self.respond_with_state(error, None)
    }

    pub fn playback(&mut self, state: PlaybackState) -> Result<()> {
        self.respond_with_state(None, Some(state))
    }

    pub fn audio(&mut self, state: crate::audio::AudioStatus) -> Result<()> {
        state.validate()?;
        self.queue_response(Response {
            pid: std::process::id() as i32,
            error: None,
            playback: None,
            audio: Some(state),
            outputs: None,
            quiet: None,
        })
    }

    fn respond_with_state(
        &mut self,
        error: Option<String>,
        playback: Option<PlaybackState>,
    ) -> Result<()> {
        self.queue_response(Response {
            pid: std::process::id() as i32,
            error,
            playback,
            audio: None,
            outputs: None,
            quiet: None,
        })
    }

    fn queue_response(&mut self, response: Response) -> Result<()> {
        let mut bytes = serde_json::to_vec(&response)?;
        if bytes.len() > 16 * 1024 {
            bail!("IPC response too large");
        }
        bytes.push(b'\n');
        // Stop returns from the engine immediately. Finish its small reply
        // before shutdown rather than leave it on a worker that may exit.
        if matches!(self.command, Command::Stop) {
            return write_message(
                &mut self.stream,
                &bytes,
                Instant::now() + Duration::from_secs(1),
            );
        }
        self.replies
            .try_send(PendingReply {
                stream: self.stream.try_clone()?,
                bytes,
                deadline: Instant::now() + Duration::from_secs(1),
            })
            .map_err(|_| anyhow::anyhow!("IPC response queue unavailable"))?;
        Ok(())
    }
}

pub fn start_server(sender: SyncSender<Request>) -> Result<()> {
    let sock_path = config::socket_path();
    // The lifecycle owner has already reclaimed any stale socket under its lock.
    let listener = bind_listener(&sock_path)?;
    let replies = response_worker();

    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            if stream.set_nonblocking(true).is_err() {
                continue;
            }
            let deadline = Instant::now() + Duration::from_millis(200);
            let Ok(line) = read_line(&mut stream, deadline) else {
                continue;
            };
            let Ok(command) = serde_json::from_slice::<Command>(&line) else {
                continue;
            };
            match sender.try_send(Request {
                command,
                stream,
                replies: replies.clone(),
            }) {
                Ok(()) => (),
                Err(mpsc::TrySendError::Full(mut request)) => {
                    let _ = request.reject("Engine command queue is busy");
                }
                Err(mpsc::TrySendError::Disconnected(_)) => break,
            }
        }
    });

    Ok(())
}

fn bind_listener(path: &Path) -> Result<UnixListener> {
    let listener = UnixListener::bind(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

pub fn send_command(cmd: &Command) -> Result<i32> {
    request(
        &config::socket_path(),
        cmd,
        Instant::now() + COMMAND_TIMEOUT,
    )
}

pub fn is_daemon_unavailable(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        cause.downcast_ref::<io::Error>().is_some_and(|error| {
            matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            )
        })
    })
}

/// Nonblocking connect and I/O share one deadline, including a full accept queue.
fn connect(path: &Path, deadline: Instant) -> Result<UnixStream> {
    let mut address: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() >= address.sun_path.len() || bytes.contains(&0) {
        bail!("invalid Unix socket path");
    }
    address.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (destination, source) in address.sun_path.iter_mut().zip(bytes) {
        *destination = *source as libc::c_char;
    }
    #[cfg(target_os = "macos")]
    {
        address.sun_len = std::mem::size_of_val(&address) as u8;
    }
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    // Ownership transfers immediately, so every error path closes the descriptor.
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error().into());
    }
    stream.set_nonblocking(true)?;
    let result = unsafe {
        libc::connect(
            fd,
            &address as *const _ as *const libc::sockaddr,
            std::mem::size_of_val(&address) as libc::socklen_t,
        )
    };
    if result < 0 {
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(libc::EINPROGRESS) {
            return Err(error.into());
        }
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .context("IPC connect timed out")?;
            let mut descriptor = libc::pollfd {
                fd: stream.as_raw_fd(),
                events: libc::POLLOUT,
                revents: 0,
            };
            let result = unsafe {
                libc::poll(
                    &mut descriptor,
                    1,
                    remaining.as_millis().max(1).min(i32::MAX as u128) as i32,
                )
            };
            if result > 0 {
                if let Some(error) = stream.take_error()? {
                    return Err(error.into());
                }
                break;
            }
            if result < 0 && io::Error::last_os_error().kind() != io::ErrorKind::Interrupted {
                return Err(io::Error::last_os_error().into());
            }
        }
    }
    Ok(stream)
}

fn pause(deadline: Instant) -> Result<()> {
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .context("IPC timed out")?;
    thread::sleep(remaining.min(Duration::from_millis(2)));
    Ok(())
}

fn write_message(stream: &mut UnixStream, mut bytes: &[u8], deadline: Instant) -> Result<()> {
    while !bytes.is_empty() {
        if Instant::now() >= deadline {
            bail!("IPC write timed out");
        }
        match stream.write(bytes) {
            Ok(0) => bail!("IPC connection closed while writing"),
            Ok(count) => bytes = &bytes[count..],
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => pause(deadline)?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

fn read_line(stream: &mut UnixStream, deadline: Instant) -> Result<Vec<u8>> {
    read_line_limit(stream, deadline, 4096)
}

fn read_line_limit(stream: &mut UnixStream, deadline: Instant, limit: usize) -> Result<Vec<u8>> {
    let mut line = Vec::new();
    loop {
        if Instant::now() >= deadline {
            bail!("IPC response timed out");
        }
        let mut byte = [0];
        match stream.read(&mut byte) {
            Ok(0) => bail!("IPC connection closed before a complete message"),
            Ok(_) if byte[0] == b'\n' => return Ok(line),
            Ok(_) => {
                line.push(byte[0]);
                if line.len() > limit {
                    bail!("IPC message too large");
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => pause(deadline)?,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        }
    }
}

pub fn request(path: &Path, command: &Command, deadline: Instant) -> Result<i32> {
    Ok(request_response(path, command, deadline)?.pid)
}

pub fn playback_status() -> Result<PlaybackState> {
    let response = request_response(
        &config::socket_path(),
        &Command::PlaybackStatus,
        Instant::now() + COMMAND_TIMEOUT,
    )?;
    if crate::lifecycle::read_pid(&config::runtime_dir())? != Some(response.pid)
        || !crate::lifecycle::process_exists(response.pid)
    {
        bail!("playback response does not match the live daemon");
    }
    response
        .playback
        .context("daemon does not support structured playback status")
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum AudioReply {
    Status(crate::audio::AudioStatus),
    Outputs(crate::audio::OutputList),
}

pub fn audio_command(command: crate::audio::AudioCommand) -> Result<AudioReply> {
    command.validate()?;
    let outputs = command == crate::audio::AudioCommand::Outputs;
    let response = request_response(
        &config::socket_path(),
        &Command::Audio { command },
        Instant::now() + COMMAND_TIMEOUT,
    )?;
    if crate::lifecycle::read_pid(&config::runtime_dir())? != Some(response.pid)
        || !crate::lifecycle::process_exists(response.pid)
    {
        bail!("audio response does not match the live daemon");
    }
    if outputs {
        if response.audio.is_some() {
            bail!("unexpected audio status for output-list request");
        }
        let list = response
            .outputs
            .context("daemon does not support output enumeration")?;
        list.validate()?;
        return Ok(AudioReply::Outputs(list));
    }
    if response.outputs.is_some() {
        bail!("unexpected output list for audio-status request");
    }
    let state = response
        .audio
        .context("daemon does not support audio controls; upgrade the engine")?;
    state.validate()?;
    Ok(AudioReply::Status(state))
}

pub fn quiet_command(
    command: crate::quiet::control::Command,
) -> Result<crate::quiet::control::Status> {
    let response = request_response(
        &config::socket_path(),
        &Command::Quiet { command },
        Instant::now() + COMMAND_TIMEOUT,
    )?;
    if crate::lifecycle::read_pid(&config::runtime_dir())? != Some(response.pid)
        || !crate::lifecycle::process_exists(response.pid)
    {
        bail!("quiet response does not match the live daemon");
    }
    if response.playback.is_some() || response.audio.is_some() || response.outputs.is_some() {
        bail!("unexpected payload for quiet request");
    }
    response
        .quiet
        .context("missing quiet response; check the engine version")
}

fn request_response(path: &Path, command: &Command, deadline: Instant) -> Result<Response> {
    let mut stream = connect(path, deadline)?;
    let message = format!("{}\n", serde_json::to_string(command)?);
    write_message(&mut stream, message.as_bytes(), deadline)?;
    let response: Response =
        serde_json::from_slice(&read_line_limit(&mut stream, deadline, 16 * 1024)?)?;
    if response.pid <= 0 {
        bail!("invalid daemon PID in IPC response");
    }
    if let Some(error) = response.error {
        bail!("daemon rejected command: {error}");
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn incomplete_messages_are_bounded_and_disconnects_are_errors() -> Result<()> {
        let (mut client, server) = UnixStream::pair()?;
        client.set_nonblocking(true)?;
        assert!(read_line(&mut client, Instant::now()).is_err());
        drop(server);
        assert!(read_line(&mut client, Instant::now() + Duration::from_secs(1)).is_err());
        Ok(())
    }

    #[test]
    fn commands_require_valid_acknowledgment() -> Result<()> {
        for reply in [
            "not json\n",
            "{\"pid\":0}\n",
            "{\"pid\":-1}\n",
            "{\"pid\":123,\"error\":\"operation failed\"}\n",
            "",
            "{\"pid\":123}\n",
        ] {
            let directory = std::env::temp_dir().join(format!(
                "klicky-protocol-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&directory)?;
            let path = directory.join("socket");
            let listener = bind_listener(&path)?;
            let server = thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_nonblocking(true).unwrap();
                let line = read_line(&mut stream, Instant::now() + Duration::from_secs(1)).unwrap();
                assert!(matches!(
                    serde_json::from_slice::<Command>(&line).unwrap(),
                    Command::Switch { .. }
                ));
                stream.write_all(reply.as_bytes()).unwrap();
            });
            let result = request(
                &path,
                &Command::Switch {
                    pack: "eg-oreo".to_string(),
                },
                Instant::now() + Duration::from_secs(1),
            );
            server.join().unwrap();
            assert_eq!(result.is_ok(), reply == "{\"pid\":123}\n");
            std::fs::remove_dir_all(directory)?;
        }
        Ok(())
    }

    #[test]
    fn unavailable_socket_errors_are_distinguished_from_timeout() {
        let missing = std::env::temp_dir().join(format!(
            "klicky-missing-socket-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let error = request(
            &missing,
            &Command::Status,
            Instant::now() + Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(is_daemon_unavailable(&error));

        let timeout = anyhow::anyhow!("IPC response timed out");
        assert!(!is_daemon_unavailable(&timeout));
    }

    #[test]
    fn command_request_times_out_after_server_accepts_without_reply() -> Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "klicky-ipc-timeout-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("socket");
        let listener = bind_listener(&path)?;
        let (accepted_tx, accepted_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_nonblocking(true).unwrap();
            read_line(&mut stream, Instant::now() + Duration::from_secs(1)).unwrap();
            accepted_tx.send(()).unwrap();
            let _ = release_rx.recv();
        });
        let path_for_client = path.clone();
        let client = thread::spawn(move || {
            request(
                &path_for_client,
                &Command::Volume { level: 0.5 },
                Instant::now() + Duration::from_millis(100),
            )
        });

        accepted_rx.recv_timeout(Duration::from_secs(1))?;
        let error = client.join().unwrap().unwrap_err();
        assert!(
            matches!(
                error.to_string().as_str(),
                "IPC response timed out" | "IPC timed out"
            ),
            "{error:#}"
        );
        release_tx.send(()).unwrap();
        server.join().unwrap();
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn socket_is_accessible_only_by_its_owner() -> Result<()> {
        let directory = std::env::temp_dir().join(format!("klicky-ipc-{}", std::process::id()));
        std::fs::create_dir_all(&directory)?;
        let path = directory.join("klicky.sock");

        let listener = bind_listener(&path)?;
        let mode = std::fs::metadata(&path)?.permissions().mode() & 0o777;
        drop(listener);
        std::fs::remove_dir_all(directory)?;

        assert_eq!(mode, 0o600);
        Ok(())
    }
}
