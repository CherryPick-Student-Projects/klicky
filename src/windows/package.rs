//! Package identity comes from Windows, never from a marker or an environment flag.
use std::time::{Duration, Instant};

use ::windows::ApplicationModel::{StartupTask, StartupTaskState};
use ::windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER};
use ::windows::Win32::Storage::Packaging::Appx::{
    GetCurrentPackageFamilyName, GetCurrentPackageFullName,
};
use ::windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};
use anyhow::{bail, Context, Result};
use windows_core::{RuntimeType, HSTRING};
use windows_future::{AsyncStatus, IAsyncOperation};

use super::startup::Status;

pub(crate) fn current() -> Result<bool> {
    let mut length = 0;
    match unsafe { GetCurrentPackageFullName(&mut length, None) } {
        APPMODEL_ERROR_NO_PACKAGE => Ok(false),
        ERROR_INSUFFICIENT_BUFFER => Ok(true),
        error => Err(std::io::Error::from_raw_os_error(error.0 as i32))
            .context("query Windows package identity"),
    }
}

/// Stable across Store package versions; queried only after current identity is confirmed.
pub(crate) fn family_name() -> Result<String> {
    let mut length = 256;
    let mut name = [0u16; 256];
    unsafe {
        GetCurrentPackageFamilyName(&mut length, Some(windows_core::PWSTR(name.as_mut_ptr())))
    }
    .ok()
    .context("query Windows package family")?;
    anyhow::ensure!(
        (2..=256).contains(&length) && name[length as usize - 1] == 0,
        "invalid Windows package family length"
    );
    String::from_utf16(&name[..length as usize - 1]).context("decode Windows package family")
}

struct Apartment;
impl Apartment {
    fn new() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn complete<T: RuntimeType>(operation: IAsyncOperation<T>, deadline: Instant) -> Result<T> {
    while operation.Status()? == AsyncStatus::Started {
        if Instant::now() >= deadline {
            let _ = operation.Cancel();
            bail!("Windows startup task timed out; check Windows Startup settings");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(operation.GetResults()?)
}

pub(super) fn startup(enabled: Option<bool>) -> Result<Status> {
    let _apartment = Apartment::new()?;
    let deadline = Instant::now() + Duration::from_secs(2);
    let task = complete(
        StartupTask::GetAsync(&HSTRING::from("KlickyStartup"))?,
        deadline,
    )?;
    let state = task.State()?;
    if let Some(status) = protected_startup_status(state, enabled)? {
        return Ok(status);
    }
    match enabled {
        Some(true) if state == StartupTaskState::Disabled => {
            let state = complete(task.RequestEnableAsync()?, deadline)?;
            if state != StartupTaskState::Enabled {
                bail!("Windows did not enable Klicky startup; check Windows Startup settings");
            }
        }
        Some(false) => task.Disable()?,
        _ => (),
    }
    match task.State()? {
        StartupTaskState::Enabled => Ok(Status::Registered),
        StartupTaskState::Disabled => Ok(Status::Absent),
        StartupTaskState::DisabledByUser => Ok(Status::DisabledByUser),
        StartupTaskState::DisabledByPolicy => Ok(Status::DisabledByPolicy),
        StartupTaskState::EnabledByPolicy => Ok(Status::EnabledByPolicy),
        _ => bail!("Unrecognized Windows startup task state"),
    }
}

fn protected_startup_status(
    state: StartupTaskState,
    enabled: Option<bool>,
) -> Result<Option<Status>> {
    if state == StartupTaskState::DisabledByUser {
        if enabled == Some(true) {
            bail!("Windows disabled Klicky startup. Enable it in Settings > Apps > Startup; Klicky will not override your choice");
        }
        return Ok(Some(Status::DisabledByUser));
    }
    if state == StartupTaskState::DisabledByPolicy {
        if enabled == Some(true) {
            bail!("Klicky startup is disabled by Windows policy");
        }
        return Ok(Some(Status::DisabledByPolicy));
    }
    if state == StartupTaskState::EnabledByPolicy {
        if enabled == Some(false) {
            bail!("Klicky startup is enabled by Windows policy and cannot be disabled here");
        }
        return Ok(Some(Status::EnabledByPolicy));
    }
    Ok(None)
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn store_preserves_user_and_policy_decisions() -> Result<()> {
        for (state, status, blocked) in [
            (
                StartupTaskState::DisabledByUser,
                Status::DisabledByUser,
                true,
            ),
            (
                StartupTaskState::DisabledByPolicy,
                Status::DisabledByPolicy,
                true,
            ),
            (
                StartupTaskState::EnabledByPolicy,
                Status::EnabledByPolicy,
                false,
            ),
        ] {
            assert_eq!(protected_startup_status(state, None)?, Some(status));
            assert_eq!(
                protected_startup_status(state, Some(!blocked))?,
                Some(status)
            );
            assert!(protected_startup_status(state, Some(blocked)).is_err());
        }
        assert_eq!(
            protected_startup_status(StartupTaskState::Disabled, Some(true))?,
            None
        );
        assert_eq!(
            protected_startup_status(StartupTaskState::Enabled, Some(false))?,
            None
        );
        Ok(())
    }

    #[test]
    fn native_package_family_agrees_with_current_process_identity() {
        if super::current().unwrap() {
            assert!(!super::family_name().unwrap().is_empty());
        } else {
            assert!(super::family_name().is_err());
        }
    }
}
