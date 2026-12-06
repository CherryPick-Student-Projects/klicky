//! Bound Unix command output and retain the leader until group cleanup.
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

const MAX_OUTPUT: usize = 64 * 1024;
const POLL: Duration = Duration::from_millis(10);

struct Process {
    child: Child,
    armed: bool,
}

impl Process {
    fn kill_group(&mut self) {
        if self.armed {
            // waitid(WNOWAIT) retains the leader's PID until this signal.
            unsafe { libc::kill(-(self.child.id() as libc::pid_t), libc::SIGKILL) };
            self.armed = false;
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.kill_group();
        let _ = self.child.wait();
    }
}

fn nonblocking(stream: &impl AsRawFd) -> io::Result<()> {
    let fd = stream.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn read_available(stream: &mut impl Read, bytes: &mut Vec<u8>) -> io::Result<bool> {
    let mut chunk = [0; 8192];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => return Ok(true),
            Ok(count) => {
                if count > MAX_OUTPUT.saturating_sub(bytes.len()) {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "command output exceeds 64 KiB per stream",
                    ));
                }
                bytes.extend_from_slice(&chunk[..count]);
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
    }
}

fn exited(pid: u32) -> io::Result<bool> {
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
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::Interrupted {
            return Ok(false);
        }
        return Err(error);
    }
    Ok(unsafe { info.assume_init().si_signo } != 0)
}

/// Deadline and output-limit failures use TimedOut and InvalidData respectively.
pub(crate) fn output(program: &str, args: &[&str], timeout: Duration) -> Result<Output> {
    let deadline = Instant::now() + timeout;
    let mut command = Command::new(program);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    #[cfg(target_os = "linux")]
    {
        let parent = std::process::id() as libc::pid_t;
        // A cancelled CLI must not orphan its separately grouped command child.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    return Err(io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
    }
    let child = command
        .spawn()
        .with_context(|| format!("failed to start {program} {}", args.join(" ")))?;
    let mut process = Process { child, armed: true };
    let mut stdout = process
        .child
        .stdout
        .take()
        .context("command stdout unavailable")?;
    let mut stderr = process
        .child
        .stderr
        .take()
        .context("command stderr unavailable")?;
    nonblocking(&stdout)?;
    nonblocking(&stderr)?;
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut status = None;
    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                format!(
                    "{program} {} timed out after {} seconds",
                    args.join(" "),
                    timeout.as_secs_f32()
                ),
            )
            .into());
        }
        let out_closed = read_available(&mut stdout, &mut out)?;
        let err_closed = read_available(&mut stderr, &mut err)?;
        if status.is_none() && exited(process.child.id())? {
            process.kill_group();
            status = Some(process.child.wait()?);
        }
        if let Some(status) = status.filter(|_| out_closed && err_closed) {
            return Ok(Output {
                status,
                stdout: out,
                stderr: err,
            });
        }
        thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
    }
}
