use super::*;
use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

#[test]
fn managed_versions_share_only_their_own_stable_root() {
    let root = std::env::temp_dir();
    assert_eq!(
        versioned_identity(&root.join("Cellar/klicky/0.9.0")).unwrap(),
        versioned_identity(&root.join("Cellar/klicky/1.0.0")).unwrap()
    );
    assert_ne!(
        versioned_identity(&root.join("Cellar/klicky/0.9.0")).unwrap(),
        versioned_identity(&root.join("other/Cellar/klicky/1.0.0")).unwrap()
    );
    assert!(Identity::PackageFamily("Muneer.Klicky_publisher".into())
        .validate()
        .is_ok());
    for family in [String::new(), "../bad".into(), "x".repeat(256)] {
        assert!(Identity::PackageFamily(family).validate().is_err());
    }
}
struct Fixture {
    root: PathBuf,
    store: Store,
}
impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "klicky-update-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
        }
        #[cfg(windows)]
        fs::create_dir(&root).unwrap();
        Self {
            store: Store {
                directory: root.join("updates"),
            },
            root,
        }
    }
    fn installation(&self) -> Installation {
        Installation {
            identity: Identity::Path(self.root.join("installation")),
            installed: "0.9.0".into(),
            route: Route::Manual,
        }
    }
    fn begin(&self, now: u64, trigger: Trigger, enabled: bool) -> Admission {
        self.store
            .begin_with(
                trigger,
                deadline(),
                || Ok(enabled),
                || Ok(self.installation()),
                || wall(now),
            )
            .unwrap()
    }
    fn reserve(&self, latest: &str) -> bool {
        self.store
            .reserve_notification_with(latest, deadline(), || Ok(self.installation()))
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}
fn wall(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}
fn deadline() -> Instant {
    Instant::now() + Duration::from_secs(5)
}
fn started(admission: Admission) -> Lease {
    match admission {
        Admission::Started(lease) => lease,
        _ => panic!("check not admitted"),
    }
}
fn success(lease: Lease, now: u64, latest: &str) {
    let check = lease
        .complete_at(
            Completion::Release {
                latest: latest.into(),
            },
            wall(now),
        )
        .unwrap()
        .unwrap();
    assert_eq!(check.latest, latest);
    assert_eq!(check.route, Route::Manual);
}

#[test]
fn persisted_cadence_opt_out_manual_refresh_and_rate_limits() {
    let fixture = Fixture::new();
    assert!(matches!(
        fixture
            .store
            .begin_with(
                Trigger::Automatic,
                deadline(),
                || Ok(false),
                || anyhow::bail!("opt-out probed installation"),
                || panic!("opt-out read clock"),
            )
            .unwrap(),
        Admission::Deferred(Decision::Disabled)
    ));
    // A malformed configuration must not disable an explicit manual check.
    let manual = fixture
        .store
        .begin_with(
            Trigger::Manual,
            deadline(),
            || anyhow::bail!("bad config"),
            || Ok(fixture.installation()),
            || wall(100),
        )
        .unwrap();
    success(started(manual), 110, "1.0.0");
    assert!(
        matches!(fixture.begin(111, Trigger::Automatic, true), Admission::Deferred(Decision::Wait(delay)) if delay == Duration::from_secs(86_399))
    );
    let manual = started(fixture.begin(111, Trigger::Manual, false));
    manual
        .complete_at(
            Completion::Failure {
                retry_after: Some(Duration::from_secs(172_800)),
            },
            wall(112),
        )
        .unwrap();
    assert!(
        matches!(fixture.begin(113, Trigger::Manual, false), Admission::Deferred(Decision::Wait(delay)) if delay == Duration::from_secs(172_799))
    );
    success(
        started(fixture.begin(172_912, Trigger::Automatic, true)),
        172_913,
        "1.1.0",
    );
    assert_eq!(fixture.store.load().unwrap().entries[0].failures, 0);
}

#[test]
fn dropped_owner_reserves_retry_and_clock_rollback_recovers() {
    let fixture = Fixture::new();
    drop(started(fixture.begin(10_000, Trigger::Automatic, true)));
    assert!(
        matches!(fixture.begin(10_001, Trigger::Automatic, true), Admission::Deferred(Decision::Wait(delay)) if delay == Duration::from_secs(3599))
    );
    assert!(
        matches!(fixture.begin(500, Trigger::Automatic, true), Admission::Deferred(Decision::Wait(delay)) if delay == Duration::from_secs(3600))
    );
    // Time asleep / a forward wall-clock jump makes the persisted reservation due.
    success(
        started(fixture.begin(500_000, Trigger::Automatic, true)),
        500_001,
        "1.0.0",
    );
}

#[test]
fn fractional_completion_does_not_shorten_cadence_or_server_cooldowns() {
    let fixture = Fixture::new();
    started(fixture.begin(100, Trigger::Manual, true))
        .complete_at(
            Completion::Failure {
                retry_after: Some(Duration::from_secs(1)),
            },
            wall(100) + Duration::from_millis(900),
        )
        .unwrap();
    let cache = fixture.store.load().unwrap();
    assert_eq!(cache.entries[0].observed_at, 100);
    assert_eq!(cache.entries[0].rate_limit_until, 102);
    let admission = fixture
        .store
        .begin_with(
            Trigger::Manual,
            deadline(),
            || Ok(false),
            || Ok(fixture.installation()),
            || wall(101) + Duration::from_millis(800),
        )
        .unwrap();
    assert!(
        matches!(admission, Admission::Deferred(Decision::Wait(delay)) if delay == Duration::from_secs(1))
    );

    let success = Fixture::new();
    started(success.begin(100, Trigger::Manual, true))
        .complete_at(
            Completion::Release {
                latest: "1.0.0".into(),
            },
            wall(100) + Duration::from_millis(900),
        )
        .unwrap();
    let cache = success.store.load().unwrap();
    assert_eq!(cache.entries[0].next_automatic, 86_501);
    assert!(cache.validate().is_ok());
    assert!(
        matches!(success.begin(100, Trigger::Automatic, true), Admission::Deferred(Decision::Wait(delay)) if delay == Duration::from_secs(86_401))
    );
}

#[test]
fn rollback_retains_the_server_floor_across_fractional_clock_phases() {
    let fixture = Fixture::new();
    started(fixture.begin(100, Trigger::Manual, true))
        .complete_at(
            Completion::Failure {
                retry_after: Some(Duration::from_millis(100)),
            },
            wall(100) + Duration::from_millis(1),
        )
        .unwrap();
    let admission = fixture
        .store
        .begin_with(
            Trigger::Manual,
            deadline(),
            || Ok(false),
            || Ok(fixture.installation()),
            || wall(50) + Duration::from_millis(999),
        )
        .unwrap();
    assert!(matches!(admission, Admission::Deferred(Decision::Wait(_))));
    let cache = fixture.store.load().unwrap();
    assert_eq!(cache.entries[0].rate_limit_until, 52);
    assert_eq!(cache.entries[0].observed_at, 50);
}

#[test]
fn impossible_deadlines_recover_but_long_server_guidance_survives_rollback() {
    let fixture = Fixture::new();
    success(
        started(fixture.begin(100, Trigger::Manual, true)),
        101,
        "1.0.0",
    );
    let mut cache = fixture.store.load().unwrap();
    cache.entries[0].next_automatic = 10_000_000_000;
    // Publish raw bytes as a corrupt fixture; production publication rejects it.
    assert!(cache.validate().is_err());
    storage::publish(
        &fixture.store.directory,
        &fixture.store.path(),
        &serde_json::to_vec(&cache).unwrap(),
        deadline(),
    )
    .unwrap();
    assert!(fixture.store.load().unwrap().notifications_suppressed);
    let lease = started(fixture.begin(102, Trigger::Automatic, true));
    lease
        .complete_at(
            Completion::Failure {
                retry_after: Some(Duration::from_secs(172_800)),
            },
            wall(103),
        )
        .unwrap();
    assert!(
        matches!(fixture.begin(50, Trigger::Manual, false), Admission::Deferred(Decision::Wait(delay)) if delay == Duration::from_secs(172_800))
    );
    assert!(fixture.store.load().unwrap().validate().is_ok());
}

#[test]
fn notification_reservations_are_per_context_and_never_move_backwards() {
    let fixture = Fixture::new();
    success(
        started(fixture.begin(100, Trigger::Manual, true)),
        101,
        "1.1.0",
    );
    assert!(!fixture.reserve("1.2.0")); // Not the checked result.
    assert!(fixture.reserve("1.1.0"));
    assert!(!fixture.reserve("1.1.0"));
    success(
        started(fixture.begin(102, Trigger::Manual, true)),
        103,
        "1.0.0",
    );
    assert!(!fixture.reserve("1.0.0"));
    success(
        started(fixture.begin(104, Trigger::Manual, true)),
        105,
        "1.2.0",
    );
    assert!(fixture.reserve("1.2.0"));
    let mut other = fixture.installation();
    other.identity = Identity::Path(fixture.root.join("other-installation"));
    other.route = Route::Scoop;
    assert!(!fixture
        .store
        .reserve_notification_with("1.2.0", deadline(), || Ok(other))
        .unwrap());
}

#[test]
fn corrupt_unknown_and_oversized_cache_recovers_without_repeat_notices() {
    for bytes in [
        b"broken".to_vec(),
        b"{\"schema_version\":2,\"notifications_suppressed\":false,\"entries\":[]}".to_vec(),
        vec![b' '; storage::LIMIT + 1],
    ] {
        let fixture = Fixture::new();
        storage::directory(&fixture.store.directory).unwrap();
        let mut file = fs::OpenOptions::new();
        file.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            file.mode(0o600);
        }
        use std::io::Write;
        file.open(fixture.store.path())
            .unwrap()
            .write_all(&bytes)
            .unwrap();
        success(
            started(fixture.begin(100, Trigger::Manual, true)),
            101,
            "1.0.0",
        );
        assert!(!fixture.reserve("1.0.0"));
        assert!(fixture.store.load().unwrap().notifications_suppressed);
    }
}

#[test]
fn installation_history_is_bounded_and_never_evicted_for_another_route() {
    let fixture = Fixture::new();
    for index in 0..CONTEXT_LIMIT {
        let mut context = fixture.installation();
        context.identity = Identity::Path(fixture.root.join(format!("installation-{index}")));
        let admission = fixture
            .store
            .begin_with(
                Trigger::Manual,
                deadline(),
                || Ok(true),
                || Ok(context),
                || wall(100),
            )
            .unwrap();
        success(started(admission), 101, "1.0.0");
    }
    assert!(fixture
        .store
        .begin_with(
            Trigger::Manual,
            deadline(),
            || Ok(true),
            || Ok(fixture.installation()),
            || wall(100)
        )
        .is_err());
    assert_eq!(fixture.store.load().unwrap().entries.len(), CONTEXT_LIMIT);
}

// Subprocess harness: no network, app launch, input hook or personal settings.
#[test]
#[ignore = "only launched by exclusion_survives_process_crash"]
fn lock_holder() {
    let Some(root) = std::env::var_os("KLICKY_UPDATE_LOCK_FIXTURE") else {
        return;
    };
    let root = PathBuf::from(root);
    let store = Store {
        directory: root.join("updates"),
    };
    let installation = Installation {
        identity: Identity::Path(root.join("installation")),
        installed: "0.9.0".into(),
        route: Route::Manual,
    };
    let _lease = started(
        store
            .begin_with(
                Trigger::Automatic,
                deadline(),
                || Ok(true),
                || Ok(installation),
                || wall(100),
            )
            .unwrap(),
    );
    fs::write(root.join("ready"), b"ready").unwrap();
    std::thread::sleep(Duration::from_secs(30));
}

#[test]
fn exclusion_survives_process_crash() {
    let fixture = Fixture::new();
    struct Child(std::process::Child);
    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let mut child = Child(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "update::coordination::tests::lock_holder",
            ])
            .env("KLICKY_UPDATE_LOCK_FIXTURE", &fixture.root)
            .spawn()
            .unwrap(),
    );
    let until = deadline();
    while !fixture.root.join("ready").exists() {
        assert!(Instant::now() < until && child.0.try_wait().unwrap().is_none());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(matches!(
        fixture
            .store
            .begin_with(
                Trigger::Automatic,
                Instant::now(),
                || Ok(true),
                || Ok(fixture.installation()),
                || wall(101)
            )
            .unwrap(),
        Admission::Busy
    ));
    child.0.kill().unwrap();
    child.0.wait().unwrap();
    assert!(matches!(
        fixture.begin(101, Trigger::Automatic, true),
        Admission::Deferred(Decision::Wait(_))
    ));
    success(
        started(fixture.begin(3700, Trigger::Automatic, true)),
        3701,
        "1.0.0",
    );
}

#[test]
fn pre_publication_failures_keep_old_cache_and_release_exclusion() {
    let fixture = Fixture::new();
    success(
        started(fixture.begin(100, Trigger::Manual, true)),
        101,
        "1.0.0",
    );
    let before = fs::read(fixture.store.path()).unwrap();
    assert!(storage::publish(
        &fixture.store.directory,
        &fixture.store.path(),
        b"replacement",
        Instant::now()
    )
    .is_err());
    assert_eq!(fs::read(fixture.store.path()).unwrap(), before);
    assert!(storage::publish(
        &fixture.store.directory,
        &fixture.store.path(),
        &vec![b' '; storage::LIMIT + 1],
        deadline()
    )
    .is_err());
    assert_eq!(fs::read(fixture.store.path()).unwrap(), before);
    assert_eq!(fs::read_dir(&fixture.store.directory).unwrap().count(), 2);
    #[cfg(unix)]
    if unsafe { libc::geteuid() } != 0 {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fixture.store.directory, fs::Permissions::from_mode(0o300)).unwrap();
        let result = storage::publish(
            &fixture.store.directory,
            &fixture.store.path(),
            b"replacement",
            deadline(),
        );
        fs::set_permissions(&fixture.store.directory, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(result.is_err());
        assert_eq!(fs::read(fixture.store.path()).unwrap(), before);
    }
    let pending = fixture.store.directory.join("metadata-v1.pending");
    let mut open = fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(0o600);
    }
    use std::io::Write;
    open.open(&pending)
        .unwrap()
        .write_all(b"crashed publication")
        .unwrap();
    success(
        started(fixture.begin(102, Trigger::Manual, true)),
        103,
        "1.1.0",
    );
    assert!(!pending.exists());
    assert_eq!(fs::read_dir(&fixture.store.directory).unwrap().count(), 2);
}

#[test]
fn manual_waiter_reuses_completion_and_rechecks_live_opt_out_under_ownership() {
    let fixture = Fixture::new();
    let first = started(fixture.begin(100, Trigger::Automatic, true));
    let observed = fixture.store.load().unwrap();
    success(first, 101, "1.0.0");
    let lock = storage::lock(&fixture.store.directory.join("metadata.lock"), deadline())
        .unwrap()
        .unwrap();
    let admission = fixture
        .store
        .admit(
            Trigger::Manual,
            deadline(),
            || anyhow::bail!("manual consulted config"),
            || Ok(fixture.installation()),
            || wall(102),
            (observed, lock),
        )
        .unwrap();
    assert!(matches!(admission, Admission::Coalesced(Some(check)) if check.latest == "1.0.0"));
    assert_eq!(fixture.store.load().unwrap().entries[0].serial, 1);
    // A caller's earlier decision to check is not authority after acquiring ownership.
    assert!(matches!(
        fixture.begin(100_000, Trigger::Automatic, false),
        Admission::Deferred(Decision::Disabled)
    ));
}

#[cfg(unix)]
#[test]
fn unsafe_permissions_links_and_foreign_types_fail_closed() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let fixture = Fixture::new();
    storage::directory(&fixture.store.directory).unwrap();
    fs::set_permissions(&fixture.store.directory, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(fixture
        .store
        .begin_with(
            Trigger::Manual,
            deadline(),
            || Ok(true),
            || Ok(fixture.installation()),
            || wall(100)
        )
        .is_err());
    fs::set_permissions(&fixture.store.directory, fs::Permissions::from_mode(0o700)).unwrap();
    let target = fixture.root.join("target");
    fs::write(&target, b"preserve").unwrap();
    symlink(&target, fixture.store.path()).unwrap();
    assert!(fixture.store.load().is_err());
    assert_eq!(fs::read(target).unwrap(), b"preserve");
    fs::remove_file(fixture.store.path()).unwrap();
    use std::os::unix::ffi::OsStrExt;
    let fifo = std::ffi::CString::new(fixture.store.path().as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    // O_NONBLOCK prevents FIFO open waiting for a writer before type rejection.
    assert!(fixture.store.load().is_err());
}

#[cfg(windows)]
#[test]
fn windows_bundle_entrypoints_share_context_but_portable_copies_do_not() {
    let fixture = Fixture::new();
    let cli = fixture.root.join("klicky.exe");
    assert_eq!(
        installation_identity(&cli, Route::Manual).unwrap(),
        installation_identity(&fixture.root.join("klicky-desktop.exe"), Route::Manual).unwrap()
    );
    assert_ne!(
        installation_identity(&cli, Route::Manual).unwrap(),
        installation_identity(&fixture.root.join("other/klicky.exe"), Route::Manual).unwrap()
    );
    assert_eq!(
        installation_identity(
            &fixture.root.join("apps/klicky/0.9.0/klicky.exe"),
            Route::Scoop
        )
        .unwrap(),
        installation_identity(
            &fixture.root.join("apps/klicky/1.0.0/klicky-desktop.exe"),
            Route::Scoop
        )
        .unwrap()
    );
}

#[test]
fn in_place_upgrades_preserve_history_and_compare_the_live_version_and_route() {
    let fixture = Fixture::new();
    success(
        started(fixture.begin(100, Trigger::Manual, true)),
        101,
        "1.0.0",
    );
    assert!(fixture.reserve("1.0.0"));
    for minor in 10..30 {
        let mut installation = fixture.installation();
        installation.installed = format!("0.{minor}.0");
        installation.route = Route::Scoop;
        let admission = fixture
            .store
            .begin_with(
                Trigger::Automatic,
                deadline(),
                || Ok(true),
                || Ok(installation),
                || wall(102),
            )
            .unwrap();
        assert!(matches!(admission, Admission::Deferred(Decision::Wait(_))));
        let cache = fixture.store.load().unwrap();
        assert_eq!(cache.entries.len(), 1);
        let entry = &cache.entries[0];
        assert_eq!(entry.next_automatic, 86_501);
        assert_eq!(entry.serial, 1);
        assert_eq!(entry.notified_through.as_deref(), Some("1.0.0"));
        assert_eq!(entry.installation.installed, format!("0.{minor}.0"));
        assert_eq!(entry.installation.route, Route::Scoop);
    }
    let mut installation = fixture.installation();
    installation.installed = "1.0.0".into();
    installation.route = Route::Scoop;
    let admission = fixture
        .store
        .begin_with(
            Trigger::Manual,
            deadline(),
            || Ok(false),
            || Ok(installation.clone()),
            || wall(103),
        )
        .unwrap();
    let check = started(admission)
        .complete_at(
            Completion::Release {
                latest: "1.0.0".into(),
            },
            wall(104),
        )
        .unwrap()
        .unwrap();
    assert!(!check.newer);
    assert_eq!(check.route, Route::Scoop);
    assert!(!fixture
        .store
        .reserve_notification_with("1.0.0", deadline(), || Ok(installation))
        .unwrap());
}
