//! Private cache I/O and persistent OS-backed exclusion. Worker-thread use only.
use anyhow::{ensure, Context, Result};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub(super) const LIMIT: usize = 64 * 1024;

fn checked(metadata: &Metadata, directory: bool) -> Result<()> {
    ensure!(
        !metadata.file_type().is_symlink()
            && metadata.is_dir() == directory
            && (directory || metadata.is_file()),
        "invalid update cache file type"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            metadata.uid() == unsafe { libc::geteuid() },
            "foreign update cache owner"
        );
        ensure!(metadata.mode() & 0o077 == 0, "update cache is not private");
        if !directory {
            ensure!(metadata.nlink() == 1, "linked update cache file");
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            metadata.file_attributes() & 0x400 == 0,
            "reparse update cache path"
        );
    }
    Ok(())
}

pub(super) fn directory(path: &Path) -> Result<()> {
    ensure!(path.is_absolute(), "update cache path must be absolute");
    #[cfg(unix)]
    let result = {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    };
    #[cfg(windows)]
    let result = fs::create_dir(path);
    match result {
        Ok(()) => (),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error.into()),
    }
    checked(&fs::symlink_metadata(path)?, true)
}

fn options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    options
}

pub(super) struct Lock {
    _file: File,
}
impl Drop for Lock {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            unsafe {
                libc::flock(self._file.as_raw_fd(), libc::LOCK_UN);
            }
        }
        // Windows closes its share-denying handle with the File.
    }
}

pub(super) fn lock(path: &Path, deadline: Instant) -> Result<Option<Lock>> {
    loop {
        let mut open = options();
        open.read(true).write(true).create(true).truncate(false);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            open.share_mode(0);
        }
        match open.open(path) {
            Ok(file) => {
                checked(&file.metadata()?, false)?;
                #[cfg(unix)]
                {
                    use std::os::fd::AsRawFd;
                    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0
                    {
                        return Ok(Some(Lock { _file: file }));
                    }
                    let error = std::io::Error::last_os_error();
                    if error.kind() != std::io::ErrorKind::WouldBlock {
                        return Err(error.into());
                    }
                }
                #[cfg(windows)]
                return Ok(Some(Lock { _file: file }));
            }
            #[cfg(windows)]
            Err(error) if matches!(error.raw_os_error(), Some(32 | 33)) => (),
            Err(error) => return Err(error.into()),
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(
            Duration::from_millis(10).min(deadline.saturating_duration_since(Instant::now())),
        );
        if Instant::now() >= deadline {
            return Ok(None);
        }
    }
}

pub(super) fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    // Publication can unlink the old inode between open and metadata. Reopen
    // that snapshot, while retaining strict single-link checks for live files.
    for _ in 0..4 {
        if let Some(bytes) = read_snapshot(path)? {
            return Ok(bytes);
        }
    }
    anyhow::bail!("update cache changed repeatedly while reading")
}

fn read_snapshot(path: &Path) -> Result<Option<Option<Vec<u8>>>> {
    let file = match options().read(true).open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Some(None)),
        Err(error) => return Err(error.into()),
    };
    let metadata = file.metadata()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() == 0 {
            return Ok(None);
        }
    }
    checked(&metadata, false)?;
    let mut bytes = Vec::new();
    file.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "update cache exceeds 64 KiB",
        )
        .into());
    }
    Ok(Some(Some(bytes)))
}

struct Temporary(PathBuf);
impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) fn publish(
    directory: &Path,
    path: &Path,
    bytes: &[u8],
    deadline: Instant,
) -> Result<()> {
    ensure!(bytes.len() <= LIMIT, "update cache exceeds 64 KiB");
    ensure!(
        Instant::now() < deadline,
        "update cache publication expired"
    );
    // Every publisher holds metadata.lock. One fixed pending path bounds debris
    // across crashes; recover only a validated private regular file.
    let pending = directory.join("metadata-v1.pending");
    match fs::symlink_metadata(&pending) {
        Ok(metadata) => {
            checked(&metadata, false)?;
            fs::remove_file(&pending)?;
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
    }
    let mut file = options().write(true).create_new(true).open(&pending)?;
    let temporary = Temporary(pending);
    let written: Result<()> = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    written?;
    match fs::symlink_metadata(path) {
        Ok(metadata) => checked(&metadata, false)?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
        Err(error) => return Err(error.into()),
    }
    #[cfg(windows)]
    loop {
        ensure!(
            Instant::now() < deadline,
            "update cache publication expired"
        );
        match fs::rename(&temporary.0, path) {
            Ok(()) => break,
            Err(error)
                if matches!(error.raw_os_error(), Some(32 | 33)) && Instant::now() < deadline =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => return Err(error).context("publish update cache"),
        }
    }
    #[cfg(unix)]
    {
        // Fail before replacement if the directory cannot be opened for sync.
        let parent = File::open(directory)?;
        ensure!(
            Instant::now() < deadline,
            "update cache publication expired"
        );
        fs::rename(&temporary.0, path).context("publish update cache")?;
        parent
            .sync_all()
            .context("update cache replacement is visible but durability is unconfirmed")?;
    }
    Ok(())
}
