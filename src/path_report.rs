//! Only public data locations belong here. Never serialize the runtime Paths object.
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Serialize;

#[derive(Serialize)]
struct Report {
    schema_version: u8,
    config_file: PathBuf,
    user_sounds_dir: PathBuf,
    bundled_sounds_dirs: Vec<PathBuf>,
    package_private_root: Option<PathBuf>,
    legacy_roots: Vec<PathBuf>,
}

impl Report {
    fn new(config_file: PathBuf, roots: Vec<PathBuf>) -> Result<Self> {
        // Both platform resolvers put the user directory first.
        let mut roots = roots.into_iter();
        Ok(Self {
            schema_version: 1,
            config_file,
            user_sounds_dir: roots.next().context("missing user sounds directory")?,
            bundled_sounds_dirs: roots.collect(),
            package_private_root: None,
            legacy_roots: Vec::new(),
        })
    }

    #[cfg(target_os = "windows")]
    fn windows(paths: &crate::windows::Paths, family: Option<&str>) -> Result<Self> {
        let mut report = Self::new(paths.config_path(), paths.sound_roots()?)?;
        if let Some(family) = family {
            // MSIX redirects new writes. Existing standalone files may remain
            // visible through the same logical paths, even within one folder.
            let local = crate::windows::Paths::shared_local_app_data()?;
            report.package_private_root = Some(
                local
                    .join("Packages")
                    .join(family)
                    .join("LocalCache")
                    .join("Local")
                    .join("Klicky"),
            );
            report.legacy_roots.push(local.join("Klicky"));
        }
        Ok(report)
    }

    fn print(&self, json: bool) -> Result<()> {
        if json {
            println!("{}", serde_json::to_string(self)?);
            return Ok(());
        }
        fn show(label: &str, path: &Path) {
            let value = path.to_string_lossy();
            if value.chars().any(char::is_control) {
                println!("{label}: {value:?}");
            } else {
                println!("{label}: {value}");
            }
        }
        show("Configuration file", &self.config_file);
        show("User sounds", &self.user_sounds_dir);
        for path in &self.bundled_sounds_dirs {
            show("Bundled sounds", path);
        }
        if let Some(path) = &self.package_private_root {
            show("Store data (new files)", path);
        }
        for path in &self.legacy_roots {
            show("Legacy data (existing files)", path);
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
pub(crate) fn run(json: bool) -> Result<()> {
    use crate::windows::{package, Paths};
    let family = package::current()?.then(package::family_name).transpose()?;
    Report::windows(&Paths::discover()?, family.as_deref())?.print(json)
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) fn run(json: bool) -> Result<()> {
    use crate::config;
    Report::new(config::config_path(), config::sound_roots())?.print(json)
}

#[cfg(all(test, target_os = "windows"))]
#[test]
fn store_keeps_logical_paths_and_distinguishes_redirected_data() -> Result<()> {
    // Simulate a default lookup already redirected inside the package.
    let local = crate::windows::Paths::shared_local_app_data()?;
    let private = local.join(r"Packages\Example_123\LocalCache\Local\Klicky");
    let paths = crate::windows::Paths::isolated(private.clone());
    let standalone = Report::windows(&paths, None)?;
    assert!(standalone.package_private_root.is_none());
    assert!(standalone.legacy_roots.is_empty());
    let store = Report::windows(&paths, Some("Example_123"))?;
    assert_eq!(store.config_file, standalone.config_file);
    assert_eq!(store.user_sounds_dir, standalone.user_sounds_dir);
    assert_eq!(store.bundled_sounds_dirs, standalone.bundled_sounds_dirs);
    assert_eq!(store.legacy_roots, [local.join("Klicky")]);
    assert_eq!(store.package_private_root, Some(private));
    Ok(())
}
