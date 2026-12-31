use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use ::windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
use anyhow::{bail, Context, Result};

use super::{files, paths::validate_pack_name, Paths};
use crate::Config;

const WRITE_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_CONFIG_BYTES: u64 = 64 * 1024;
static NONCE: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone)]
pub struct ConfigStore {
    paths: Paths,
}

impl ConfigStore {
    pub fn new(paths: Paths) -> Self {
        Self { paths }
    }

    /// Blocking filesystem operation; keep off input, audio and GUI callbacks.
    pub fn load(&self) -> Result<Config> {
        self.update_inner(None::<fn(&mut Config) -> Result<()>>)
    }

    /// Reread and apply a patch while holding the per-user writer lock.
    /// The returned configuration is persisted, not confirmation of active playback.
    pub fn update(&self, patch: impl FnOnce(&mut Config) -> Result<()>) -> Result<Config> {
        self.update_inner(Some(patch))
    }

    fn update_inner(
        &self,
        patch: Option<impl FnOnce(&mut Config) -> Result<()>>,
    ) -> Result<Config> {
        let deadline = Instant::now() + WRITE_TIMEOUT;
        self.paths.ensure_data_dir()?;
        let _writer = files::lock(&self.paths.writer_lock(), deadline)?;
        self.paths.ensure_data_dir()?;
        let path = self.paths.config_path();
        let (mut config, existing) = load_config(&path)?;
        let changed = patch.is_some();
        if let Some(patch) = patch {
            patch(&mut config)?;
            config.validate()?;
            validate_pack_name(&config.sound_pack)?;
        }
        if changed || !existing {
            replace(&path, toml::to_string_pretty(&config)?.as_bytes(), deadline)?;
        }
        Ok(config)
    }
}

fn load_config(path: &Path) -> Result<(Config, bool)> {
    (|| -> Result<(Config, bool)> {
        files::check_file_if_present(path)?;
        let mut contents = String::new();
        let existing = match OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(path)
        {
            Ok(file) => {
                files::check_metadata(&file.metadata()?, path, false)?;
                file.take(MAX_CONFIG_BYTES + 1)
                    .read_to_string(&mut contents)?;
                if contents.len() as u64 > MAX_CONFIG_BYTES {
                    bail!("Windows configuration exceeds 64 KiB");
                }
                true
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => false,
            Err(error) => return Err(error.into()),
        };
        let config: Config = if existing {
            toml::from_str(&contents)?
        } else {
            Config::default()
        };
        config.validate()?;
        validate_pack_name(&config.sound_pack)?;
        Ok((config, existing))
    })()
    .with_context(|| format!("load configuration {}", path.display()))
}

struct Temporary {
    path: PathBuf,
    file: Option<File>,
    remove_on_drop: bool,
}

impl Drop for Temporary {
    fn drop(&mut self) {
        // Close before removal on Windows; only ever remove our own create-new file.
        drop(self.file.take());
        if !self.remove_on_drop {
            return;
        }
        if let Err(error) = fs::remove_file(&self.path) {
            if error.kind() != io::ErrorKind::NotFound {
                eprintln!(
                    "Could not remove temporary configuration {}: {error}",
                    self.path.display()
                );
            }
        }
    }
}

fn replace(path: &Path, contents: &[u8], deadline: Instant) -> Result<()> {
    let parent = path.parent().context("configuration has no parent")?;
    let mut temporary = None;
    for _ in 0..64 {
        let candidate = parent.join(format!(
            ".config.toml.{}.{}.tmp",
            std::process::id(),
            NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .share_mode(0)
            .open(&candidate)
        {
            Ok(file) => {
                temporary = Some(Temporary {
                    path: candidate,
                    file: Some(file),
                    remove_on_drop: true,
                });
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
            Err(error) => return Err(error).context("create temporary configuration"),
        }
    }
    let Some(mut temporary) = temporary else {
        bail!("too many temporary configuration name collisions");
    };
    let mut file = temporary
        .file
        .take()
        .context("temporary configuration is closed")?;
    file.write_all(contents)?;
    file.sync_all()?;
    drop(file);
    loop {
        files::check_file_if_present(path)?;
        match fs::rename(&temporary.path, path) {
            Ok(()) => {
                temporary.remove_on_drop = false;
                return Ok(());
            }
            Err(error) if files::sharing_violation(&error) && Instant::now() < deadline => {
                thread::sleep(files::RETRY_INTERVAL)
            }
            Err(error) => {
                return Err(error).context("replace Windows configuration; previous file retained")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_playback_patches_preserve_the_update_opt_out() {
        let root = std::env::temp_dir().join(format!(
            "klicky-update-settings-{}-{}",
            std::process::id(),
            NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let store = ConfigStore::new(Paths::isolated(root.clone()));
        store
            .update(|config| {
                config.updates.automatic = false;
                Ok(())
            })
            .unwrap();
        let pack = store.clone();
        let volume = store.clone();
        let output = store.clone();
        let threads = [
            thread::spawn(move || {
                pack.update(|config| {
                    config.sound_pack = "cherrymx-black-abs".into();
                    Ok(())
                })
            }),
            thread::spawn(move || {
                volume.update(|config| {
                    config.volume = 0.37;
                    Ok(())
                })
            }),
            thread::spawn(move || {
                output.update(|config| {
                    config.audio_output = crate::audio::OutputPreference::Device {
                        backend: crate::audio::Backend::Wasapi,
                        id: "fixture-output".into(),
                    };
                    Ok(())
                })
            }),
        ];
        for thread in threads {
            thread.join().unwrap().unwrap();
        }
        let saved = store.load().unwrap();
        assert!(!saved.updates.automatic);
        assert_eq!(saved.sound_pack, "cherrymx-black-abs");
        assert_eq!(saved.volume, 0.37);
        assert_eq!(
            saved.audio_output,
            crate::audio::OutputPreference::Device {
                backend: crate::audio::Backend::Wasapi,
                id: "fixture-output".into(),
            }
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn config_load_errors_include_the_path_and_keep_the_cause() {
        let root = std::env::temp_dir().join(format!(
            "Klicky Café settings {}-{}",
            std::process::id(),
            NONCE.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("config.toml");
        let (config, existing) = load_config(&path).unwrap();
        assert!(!existing);
        assert_eq!(config.volume, Config::default().volume);
        assert!(!path.exists());

        let malformed = b"volume = [";
        fs::write(&path, malformed).unwrap();
        let error = load_config(&path).unwrap_err();
        assert!(
            error.to_string().contains(&*path.to_string_lossy()),
            "{error:#}"
        );
        assert!(
            error.downcast_ref::<toml::de::Error>().is_some(),
            "{error:#}"
        );
        assert_eq!(fs::read(&path).unwrap(), malformed);

        let invalid = b"sound_pack = 'eg-oreo'\nvolume = 2.0\n";
        fs::write(&path, invalid).unwrap();
        let error = load_config(&path).unwrap_err();
        assert!(
            error.to_string().contains(&*path.to_string_lossy()),
            "{error:#}"
        );
        assert!(
            error.root_cause().to_string().contains("configured volume"),
            "{error:#}"
        );
        assert_eq!(fs::read(&path).unwrap(), invalid);

        let locked = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let error = load_config(&path).unwrap_err();
        assert!(
            error.to_string().contains(&*path.to_string_lossy()),
            "{error:#}"
        );
        assert!(error.downcast_ref::<io::Error>().is_some(), "{error:#}");
        drop(locked);
        assert_eq!(fs::read(&path).unwrap(), invalid);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
