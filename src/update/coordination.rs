//! Cache/exclusion foundation. No helper calls it automatically yet.
//! Keep all operations off input, audio and UI callbacks. A Lease owns exclusion
//! through a caller-owned bounded check; dropping/crashing releases the OS lock.
mod storage;
#[cfg(test)]
mod tests;
use super::{
    schedule::{CheckResult, Decision, History, Schedule, Trigger},
    Check, Route,
};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CONTEXT_LIMIT: usize = 16;
const HOUR: u64 = 3600;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Identity {
    Path(PathBuf),
    PackageFamily(String),
}

impl Identity {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Path(path) => ensure!(
                path.is_absolute() && path.to_str().is_some_and(|value| value.len() <= 4096),
                "invalid cached installation path"
            ),
            Self::PackageFamily(family) => ensure!(
                !family.is_empty()
                    && family.len() <= 255
                    && family
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte)),
                "invalid cached package family"
            ),
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Installation {
    identity: Identity,
    installed: String,
    route: Route,
}

impl Installation {
    fn current() -> Result<Self> {
        let executable = std::env::current_exe()?.canonicalize()?;
        let route = super::detect(&executable)?;
        let context = Self {
            route,
            identity: installation_identity(&executable, route)?,
            installed: super::CURRENT.into(),
        };
        context.validate()?;
        Ok(context)
    }

    fn validate(&self) -> Result<()> {
        self.identity.validate()?;
        validate_version(&self.installed)
    }
}

fn installation_identity(executable: &std::path::Path, route: Route) -> Result<Identity> {
    // Windows' CLI and desktop are two entrypoints into one installed bundle.
    // Detect the route using the actual current executable before normalizing.
    #[cfg(windows)]
    if route == Route::Store {
        return Ok(Identity::PackageFamily(
            crate::windows::package::family_name()?,
        ));
    }
    #[cfg(windows)]
    if route == Route::Scoop {
        // detect() verified the real version directory and both owner manifests.
        return versioned_identity(
            executable
                .parent()
                .context("Scoop executable has no directory")?,
        );
    }
    #[cfg(target_os = "macos")]
    if route == Route::Homebrew {
        let keg = std::path::Path::new(
            option_env!("KLICKY_MACOS_INSTALL_BINARY")
                .context("Homebrew launcher is unavailable")?,
        )
        .parent()
        .and_then(std::path::Path::parent)
        .context("Homebrew launcher has no prefix")?
        .canonicalize()?;
        return versioned_identity(&keg);
    }
    #[cfg(target_os = "linux")]
    let _ = route;
    #[cfg(windows)]
    if executable.file_name().is_some_and(|name| {
        name.eq_ignore_ascii_case("klicky.exe") || name.eq_ignore_ascii_case("klicky-desktop.exe")
    }) {
        if let Some(parent) = executable.parent() {
            return Ok(Identity::Path(parent.to_owned()));
        }
    }
    Ok(Identity::Path(executable.to_owned()))
}

#[cfg(any(windows, target_os = "macos", test))]
fn versioned_identity(version_root: &std::path::Path) -> Result<Identity> {
    Ok(Identity::Path(
        version_root
            .parent()
            .context("managed version has no stable app root")?
            .to_owned(),
    ))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum StoredResult {
    Release { latest: String },
    Failure,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    installation: Installation,
    serial: u64,
    observed_at: u64,
    next_automatic: u64,
    rate_limit_until: u64,
    failures: u8,
    result: Option<StoredResult>,
    notified_through: Option<String>,
}

impl Entry {
    fn history(&self, now: u64) -> History {
        History {
            automatic_in: Duration::from_secs(self.next_automatic.saturating_sub(now)),
            rate_limit_in: Duration::from_secs(self.rate_limit_until.saturating_sub(now)),
            failures: self.failures,
        }
    }

    fn set_history(&mut self, now: SystemTime, history: History) -> Result<()> {
        let observed = now.duration_since(UNIX_EPOCH)?;
        // Round the absolute deadline up. Truncating completion first can admit
        // a request before the server's lower bound. Keep observation floored
        // so another admission in the same second is not a clock rollback.
        let absolute = |delay: Duration| -> Result<u64> {
            if delay.is_zero() {
                return Ok(observed.as_secs());
            }
            Ok(seconds_ceil(
                observed
                    .checked_add(delay)
                    .context("update deadline overflow")?,
            ))
        };
        let next_automatic = absolute(history.automatic_in)?;
        let rate_limit_until = absolute(history.rate_limit_in)?;
        self.next_automatic = next_automatic;
        self.rate_limit_until = rate_limit_until;
        self.observed_at = observed.as_secs();
        self.failures = history.failures;
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cache {
    schema_version: u32,
    notifications_suppressed: bool,
    entries: Vec<Entry>,
}

impl Cache {
    fn empty(suppressed: bool) -> Self {
        Self {
            schema_version: 1,
            notifications_suppressed: suppressed,
            entries: Vec::new(),
        }
    }
    fn validate(&self) -> Result<()> {
        ensure!(
            self.schema_version == 1 && self.entries.len() <= CONTEXT_LIMIT,
            "invalid update cache schema/size"
        );
        for (index, entry) in self.entries.iter().enumerate() {
            entry.installation.validate()?;
            ensure!(
                entry.failures <= 6 && entry.serial < u64::MAX,
                "invalid update history"
            );
            for time in [
                entry.observed_at,
                entry.next_automatic,
                entry.rate_limit_until,
            ] {
                ensure!(
                    UNIX_EPOCH.checked_add(Duration::from_secs(time)).is_some(),
                    "invalid update time"
                );
            }
            ensure!(
                entry.next_automatic >= entry.observed_at
                    && entry.rate_limit_until >= entry.observed_at
                    && entry.next_automatic - entry.observed_at
                        <= super::schedule::DAY
                            .as_secs()
                            .saturating_add(1)
                            .max(entry.rate_limit_until - entry.observed_at),
                "inconsistent cached update deadlines"
            );
            ensure!(
                !self.entries[..index]
                    .iter()
                    .any(|other| other.installation.identity == entry.installation.identity),
                "duplicate cached installation"
            );
            if let Some(StoredResult::Release { latest }) = &entry.result {
                validate_version(latest)?;
            }
            if let Some(latest) = &entry.notified_through {
                validate_version(latest)?;
            }
        }
        Ok(())
    }
}

fn validate_version(value: &str) -> Result<()> {
    ensure!(value.len() <= 64, "cached version is too long");
    super::version(value)?;
    Ok(())
}

fn seconds_ceil(value: Duration) -> u64 {
    value
        .as_secs()
        .saturating_add(u64::from(value.subsec_nanos() != 0))
}

fn wall_seconds(now: SystemTime) -> Result<u64> {
    Ok(now.duration_since(UNIX_EPOCH)?.as_secs())
}

fn after_check(history: History, result: CheckResult) -> Result<History> {
    let mut schedule = Schedule::from_history(
        Duration::ZERO,
        History {
            rate_limit_in: Duration::ZERO,
            ..history
        },
    )?;
    ensure!(
        schedule.request(Duration::ZERO, Trigger::Manual, true) == Decision::Start,
        "check was not admitted"
    );
    schedule.complete(Duration::ZERO, result)?;
    Ok(schedule.history(Duration::ZERO))
}

pub enum Admission {
    Started(Lease),
    /// Another owner completed while this manual caller waited. Reuse its result.
    Coalesced(Option<Check>),
    Deferred(Decision),
    Busy,
}

/// Reuses a validated release from the existing checker, never another parser.
pub enum Completion {
    Release { latest: String },
    Failure { retry_after: Option<Duration> },
}

pub struct Store {
    directory: PathBuf,
}

impl Store {
    pub fn current() -> Result<Self> {
        #[cfg(windows)]
        let directory = {
            let paths = crate::windows::Paths::discover()?;
            paths.ensure_data_dir()?;
            paths.data_dir().join("updates")
        };
        #[cfg(unix)]
        let directory = crate::config::update_directory()?;
        Ok(Self { directory })
    }

    fn path(&self) -> PathBuf {
        self.directory.join("metadata-v1.json")
    }

    fn load(&self) -> Result<Cache> {
        let bytes = match storage::read(&self.path()) {
            Ok(bytes) => bytes,
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::InvalidData) =>
            {
                return Ok(Cache::empty(true))
            }
            Err(error) => return Err(error),
        };
        match bytes {
            None => Ok(Cache::empty(false)),
            Some(bytes) => match serde_json::from_slice::<Cache>(&bytes) {
                Ok(cache) if cache.validate().is_ok() => Ok(cache),
                // Recover checks, but prefer a missed notice to repeats after corruption.
                _ => Ok(Cache::empty(true)),
            },
        }
    }

    fn publish(&self, cache: &Cache, deadline: Instant) -> Result<()> {
        cache.validate()?;
        storage::publish(
            &self.directory,
            &self.path(),
            &serde_json::to_vec(cache)?,
            deadline,
        )
    }

    /// Native integration owns its startup gate and supplies the live automatic preference under ownership.
    /// Manual refresh does not consult preferences and remains available if config is bad.
    pub fn begin(
        &self,
        trigger: Trigger,
        deadline: Instant,
        automatic_enabled: impl FnOnce() -> Result<bool>,
    ) -> Result<Admission> {
        self.begin_with(
            trigger,
            deadline,
            automatic_enabled,
            Installation::current,
            SystemTime::now,
        )
    }

    fn begin_with(
        &self,
        trigger: Trigger,
        deadline: Instant,
        automatic_enabled: impl FnOnce() -> Result<bool>,
        installation: impl FnOnce() -> Result<Installation>,
        now: impl FnOnce() -> SystemTime,
    ) -> Result<Admission> {
        storage::directory(&self.directory)?;
        let observed = self.load()?;
        let Some(lock) = storage::lock(&self.directory.join("metadata.lock"), deadline)? else {
            return Ok(Admission::Busy);
        };
        self.admit(
            trigger,
            deadline,
            automatic_enabled,
            installation,
            now,
            (observed, lock),
        )
    }

    fn admit(
        &self,
        trigger: Trigger,
        deadline: Instant,
        automatic_enabled: impl FnOnce() -> Result<bool>,
        installation: impl FnOnce() -> Result<Installation>,
        now: impl FnOnce() -> SystemTime,
        ownership: (Cache, storage::Lock),
    ) -> Result<Admission> {
        let (observed, lock) = ownership;
        // Every eligibility/context decision below happens after OS ownership.
        let enabled = trigger == Trigger::Manual || automatic_enabled()?;
        if !enabled {
            return Ok(Admission::Deferred(Decision::Disabled));
        }
        let installation = installation()?;
        installation.validate()?;
        let timestamp = now();
        let now = wall_seconds(timestamp)?;
        let mut cache = self.load()?;
        let index = match cache
            .entries
            .iter()
            .position(|entry| entry.installation.identity == installation.identity)
        {
            Some(index) => index,
            None => {
                // Do not evict notification history and accidentally resubmit a notice.
                ensure!(
                    cache.entries.len() < CONTEXT_LIMIT,
                    "update cache installation limit reached"
                );
                cache.entries.push(Entry {
                    installation: installation.clone(),
                    serial: 0,
                    observed_at: now,
                    next_automatic: now,
                    rate_limit_until: now,
                    failures: 0,
                    result: None,
                    notified_through: None,
                });
                cache.entries.len() - 1
            }
        };
        let entry = &mut cache.entries[index];
        let mut publish_needed = entry.installation != installation;
        // Version/route describe this executable, never the stable identity.
        // Refresh them under ownership while preserving cadence and reservations.
        entry.installation = installation.clone();
        let observed_serial = observed
            .entries
            .iter()
            .find(|item| item.installation.identity == installation.identity)
            .map_or(0, |entry| entry.serial);
        if trigger == Trigger::Manual && entry.serial > observed_serial && entry.result.is_some() {
            let check = cached_check(entry)?;
            if publish_needed {
                self.publish(&cache, deadline)?;
            }
            return Ok(Admission::Coalesced(check));
        }
        if now < entry.observed_at {
            let remaining_limit = entry.rate_limit_until.saturating_sub(entry.observed_at);
            entry.set_history(
                timestamp,
                History {
                    automatic_in: Duration::from_secs(HOUR),
                    rate_limit_in: Duration::from_secs(remaining_limit),
                    failures: entry.failures,
                },
            )?;
            publish_needed = true;
        }
        let history = cache.entries[index].history(now);
        let mut schedule = Schedule::from_history(Duration::ZERO, history)?;
        let decision = schedule.request(Duration::ZERO, trigger, enabled);
        if decision != Decision::Start {
            if publish_needed {
                self.publish(&cache, deadline)?;
            }
            return Ok(Admission::Deferred(decision));
        }
        // Publish a retry reservation before launching work. Crash/drop cannot storm checks.
        let reservation = after_check(history, CheckResult::Failure { retry_after: None })?;
        cache.entries[index].set_history(timestamp, reservation)?;
        self.publish(&cache, deadline)?;
        Ok(Admission::Started(Lease {
            store: Self {
                directory: self.directory.clone(),
            },
            cache,
            index,
            history,
            lock,
            deadline,
        }))
    }

    /// Reserve before notification submission. Crash may lose a notice; never claim
    /// exactly-once visible delivery. Cached routes are never installation authority.
    pub fn reserve_notification(&self, latest: &str, deadline: Instant) -> Result<bool> {
        self.reserve_notification_with(latest, deadline, Installation::current)
    }

    fn reserve_notification_with(
        &self,
        latest: &str,
        deadline: Instant,
        installation: impl FnOnce() -> Result<Installation>,
    ) -> Result<bool> {
        validate_version(latest)?;
        storage::directory(&self.directory)?;
        let Some(_lock) = storage::lock(&self.directory.join("metadata.lock"), deadline)? else {
            return Ok(false);
        };
        let installation = installation()?;
        installation.validate()?;
        let mut cache = self.load()?;
        if cache.notifications_suppressed {
            return Ok(false);
        }
        let Some(entry) = cache
            .entries
            .iter_mut()
            .find(|item| item.installation.identity == installation.identity)
        else {
            return Ok(false);
        };
        let matches = matches!(&entry.result, Some(StoredResult::Release { latest: value }) if value == latest);
        let latest_version = super::version(latest)?;
        let newer = latest_version > super::version(&installation.installed)?;
        let already = entry.notified_through.as_deref().is_some_and(|version| {
            super::version(version).is_ok_and(|version| version >= latest_version)
        });
        if !matches || !newer || already {
            return Ok(false);
        }
        entry.installation = installation;
        entry.notified_through = Some(latest.into());
        self.publish(&cache, deadline)?;
        Ok(true)
    }
}

pub struct Lease {
    store: Store,
    cache: Cache,
    index: usize,
    history: History,
    lock: storage::Lock,
    deadline: Instant,
}

impl Lease {
    pub fn complete(self, result: Completion) -> Result<Option<Check>> {
        self.complete_at(result, SystemTime::now())
    }

    fn complete_at(mut self, result: Completion, now: SystemTime) -> Result<Option<Check>> {
        let (result, policy) = match result {
            Completion::Release { latest } => {
                validate_version(&latest)?;
                (StoredResult::Release { latest }, CheckResult::Success)
            }
            Completion::Failure { retry_after } => {
                (StoredResult::Failure, CheckResult::Failure { retry_after })
            }
        };
        let history = after_check(self.history, policy)?;
        let entry = &mut self.cache.entries[self.index];
        entry.set_history(now, history)?;
        entry.serial = entry
            .serial
            .checked_add(1)
            .context("update metadata serial exhausted")?;
        entry.result = Some(result);
        self.store.publish(&self.cache, self.deadline)?;
        let check = cached_check(&self.cache.entries[self.index])?;
        drop(self.lock);
        Ok(check)
    }
}

fn cached_check(entry: &Entry) -> Result<Option<Check>> {
    match &entry.result {
        Some(StoredResult::Release { latest }) => Ok(Some(Check {
            route: entry.installation.route,
            latest: latest.clone(),
            newer: super::version(latest)? > super::version(&entry.installation.installed)?,
        })),
        _ => Ok(None),
    }
}
