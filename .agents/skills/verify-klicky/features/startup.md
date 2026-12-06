# Login startup and background session

Users manage starting Klicky at login separately from temporary Pause and session
start/stop. Windows may independently disable startup approval.

## Sub-features

- `startup-observe`: report registration and responsive session state honestly.
- `startup-tray`: add/remove registration without changing current Pause/PID.
- `startup-cli-enable-disable`: service registration with documented start/stop.
- `startup-cli-session`: start/stop the current bundle without changing registration.

## How to get to it (user POV)

- Run `klicky service status`, `service enable`, `service disable`,
  `service start --paused` or `service stop`.
- Open **Start with Windows > Add Klicky to startup**, **Remove Klicky from
  startup**, **Refresh startup status** or **Windows startup settings**.

## Driving it with the public CLI/tray

Preconditions:

- Explicit startup-mutation scope in a disposable Windows user, an owned bundle
  and no conflicting startup entry. Record the original registration/approval.
- These source-build journeys exercise standalone startup, not Store startup tasks.
- Startup registration and `service start` need the sibling `klicky-desktop.exe`.
  Build both binaries from the same checkout before starting this journey. With
  the default target directory from Launch, run:

  ```powershell
  cargo build --locked --bin klicky --bin klicky-desktop
  if ($LASTEXITCODE -ne 0) { throw 'Startup journey build failed' }
  $desktopBinary = Join-Path (Split-Path $binary) 'klicky-desktop.exe'
  $desktopVersion = (& $desktopBinary --version | Out-String).Trim()
  if ($LASTEXITCODE -ne 0) { throw 'Desktop version check failed' }
  $expectedDesktopVersion = ((& $binary --version | Out-String).Trim() -replace '^klicky ', 'klicky-desktop ')
  if ($LASTEXITCODE -ne 0 -or $desktopVersion -cne $expectedDesktopVersion) { throw 'Desktop and CLI versions differ' }
  $desktopVersion | Set-Content -LiteralPath (Join-Path $evidence 'desktop-version.txt')
  Get-FileHash -LiteralPath $binary,$desktopBinary -Algorithm SHA256
  ```

  For a custom target directory, use that same `--target-dir` for the build.
  Retain the build output, both paths/hashes and desktop version in `$evidence`;
  require the desktop version to match the CLI/manifest before mutation. A
  missing or stale sibling is a failed precondition, not a fallback to an install.

- **Observe.** Capture `& $binary service status`, desktop diagnostics and the
  tray **Start with Windows** submenu. Require consistent registration and live
  state. Choose **Refresh startup status**, reopen and capture the result.
- **Tray registration.** While the owned desktop is paused, choose **Add Klicky
  to startup**. Require the registered label, `service status` readback and an
  owned shortcut in the disposable user's Startup folder targeting the source
  bundle. Require unchanged PID/Pause. Keep registration present for the next
  Windows approval inspection.
- **Windows approval.** While that owned tray is still running, choose
  **Windows startup settings** and inspect the entry only within scope. A
  disabled/policy-controlled state must remain visible; do not overwrite
  approval or foreign entries to make a check pass.
- **Tray removal.** Return to Klicky's menu and choose **Remove Klicky from
  startup**; require the owned shortcut absent with the same live PID/Pause.
- **CLI session.** After ownership confirmation, run `& $binary service stop`
  and require actual exit. Run `& $binary service start --paused`; require the
  new diagnostics PID, matching source bundle, paused state and unchanged login
  registration. Verify the new diagnostics PID, executable path and start time,
  then replace the retained `$desktop` process object with this newly owned
  process before further controls/cleanup.
- **CLI registration.** With that verified bundle, run `& $binary service enable`;
  require registered startup and a responsive matching bundle. Run
  `& $binary service disable`; require registration removed and confirmed owned
  process exit. These CLI operations intentionally differ from tray registration.
- **Restore.** Restore the recorded registration under the agreed scope, then
  clean up any verified process this journey started. Retain shortcut target,
  status and process-exit evidence, without publishing personal paths.

## Gotchas

- No login/startup mutation is authorized by an offline pack-validation request.
- `service start` can return an existing matching app. Verify process identity;
  do not claim you created or own it without evidence.
- A registered shortcut is not proof of a real login launch. Login/reboot and
  Store task lifecycle remain unverified unless separately exercised.
- Foreign/edited entries and Windows policy states are blockers to mutation;
  preserve them. Use the maintained [Windows guide](../../../../docs/WINDOWS.md)
  for installation-specific lifecycle details.
