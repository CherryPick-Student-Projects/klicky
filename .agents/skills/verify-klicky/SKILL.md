---
name: verify-klicky
description: Verify Klicky's Windows desktop and public CLI behavior with retained evidence. Use for sound-pack validation, playback controls, volume, audio routing or login startup; distinguish offline CLI proof from native tray and physical audio qualification.
---

# Verify Klicky

Klicky is a native keyboard-sound app, not a web service. Its Windows console
entry point drives the same engine as the notification-area app. The repeatable,
isolated baseline here is the public `validate-pack` CLI; desktop journeys need
an agreed disposable Windows user/session. Read the [feature map](features/README.md)
before selecting a journey. Linux/macOS have different CLI and helper contracts;
use [the CLI reference](../../../docs/CLI.md) and their platform guides rather
than applying Windows commands to them. The website is a separate surface covered
by [website verification](../../../docs/WEBSITE.md#preview-and-validate).

## Launch

Run from the repository root on Windows 11 x64 with PowerShell 7 and the
[Windows source-build prerequisites](../../../docs/WINDOWS.md).
Rust must satisfy `Cargo.toml`; use MSVC and the Windows SDK resource compiler.
For this short-lived CLI there is no server or PTY prompt: build once, then run
each command in its own child process with captured stdout/stderr and exit code.

```powershell
cargo build --locked --bin klicky
if ($LASTEXITCODE -ne 0) { throw 'Klicky build failed' }
$binary = (Resolve-Path ./target/debug/klicky.exe).Path
$helper = './.agents/skills/verify-klicky/scripts/verify-pack.ps1'
pwsh -NoProfile -File $helper -Mode Doctor -Binary $binary
if ($LASTEXITCODE -ne 0) { throw 'Klicky doctor failed' }
```

Doctor must report the manifest version, recognize `validate-pack`, and print
the exact executable SHA-256. A version alone cannot identify a build. Retain
the successful build output with the run evidence; an old binary is not proof
of current source. Missing Rust/MSVC/SDK is a setup failure, not permission to
install tools or substitute a released app that lacks this unreleased command.
The offline journey starts from fresh pack fixtures, without a config, auth,
network, keyboard hook, audio stream or login registration.

For **desktop journeys only**, first agree the test user/session, personal-data
and hardware scope. Windows discovers real Known Folders; overriding `HOME`,
`USERPROFILE`, `APPDATA` or `LOCALAPPDATA` does not isolate configuration. Copies
of the EXE still share the current user's configuration and session endpoint.
Never double-drive an existing desktop. Use a disposable Windows user/session
with no existing instance and empty Klicky data; stop if those conditions cannot
be established. Supply the checkout's bundled packs explicitly:

```powershell
$evidence = Join-Path ([IO.Path]::GetTempPath()) ('klicky-desktop-verification-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $evidence | Out-Null
$previousSounds = [Environment]::GetEnvironmentVariable('KLICKY_SYSTEM_SOUNDS_DIR', 'Process')
$env:KLICKY_SYSTEM_SOUNDS_DIR = (Resolve-Path ./sounds).Path
& $binary status  # Must say 'Klicky is not running'; failure is not absence.
$desktop = Start-Process -FilePath $binary -ArgumentList 'start','--paused','--seconds','300' -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $evidence 'desktop.stdout.txt') -RedirectStandardError (Join-Path $evidence 'desktop.stderr.txt')
```

Save `$desktop.Id`, executable path and start time in `$evidence`. Within 15 seconds,
poll `diagnostics`: its `process_id` must equal `$desktop.Id`, snapshot state must
be `paused` (`status` displays `Paused`), and `audio status` must finish initialization. `available` is required
for a playback journey; `unavailable`/`recovering` is a failed precondition unless
that is the recovery state being tested. The tray must be present and usable.
Abort and clean up on launch failure. A 300-second limit bounds abandoned runs;
never silently start a replacement instance if it expires mid-journey.

## Doctor

`pwsh -NoProfile -File $helper -Mode Doctor -Binary $binary` is the offline,
read-only check. It launches only `--version` and `validate-pack --help`, with
15-second deadlines, and reports executable identity. Run it whenever behavior
looks inconsistent. It creates no fixture or evidence directory.

For an owned desktop, additionally read `diagnostics`, `status` and `audio status`.
Verify the live PID against the saved process, executable path/start time and
build hash before any mutation. Recheck if the process changes. An endpoint that
does not answer is unknown, not a stopped engine and not permission to overwrite
offline settings. Do not use service start/stop to adopt somebody else's process.

## Drive

The shipped helper exercises the real public CLI and its real decoder:

```powershell
pwsh -NoProfile -File $helper -Mode VerifyPack -Binary $binary
if ($LASTEXITCODE -ne 0) { throw 'Pack journey failed; inspect retained evidence' }
```

It prints a unique evidence directory under the system temp directory. It copies
`sounds/cherrymx-black-abs` into a fresh path containing spaces and Unicode, checks
acceptance, then checks malformed JSON and a missing directory. It asserts actual
exit codes/output and compares fixture hashes before/after each call. This is
`pack-validate` in the map, not proof of pack switching or audible playback.

Use exact CLI commands in the selected feature file for desktop controls. Drive
tray alternatives through accessible menu names with the available native UI
tool, or have a human perform them; retain before/action/after evidence. There is
no repository tray automation harness, CDP endpoint or browser selector. Do not
invent one or substitute internal setters for user actions. Report unavailable
UI automation as a blocked entry point, even if its CLI equivalent passes.

## Evidence

The helper creates `klicky-verification-<guid>` beneath the system temp directory
(or beneath an explicit `-EvidenceRoot` parent). `evidence.json` contains binary
hash/version, source revision/tree status, each command's argument array,
stdout/stderr/exit code, before/after pack hashes, config existence/hashes and
cleanup status. `transcript.txt` is the readable action/result record. Keep both,
including on failure. The current user's standalone and Store config files are
hashed without copying their contents; a concurrent edit fails the unchanged
check and needs investigation. If the first config read fails, snapshot fields
remain null and both evidence files retain the error without running app commands.
Hash equality is scoped observation, not a trace
proving absence of all filesystem/network activity. The offline call path has
no update request or service operation; this is not a dry-run mode.

For desktop proofs, record the feature/sub-feature, entry point, build hash,
owned PID, OS/audio hardware, command and immediate result, then a second status
or diagnostics view and relevant persisted config fields. Capture tray screenshots
or recordings for tray journeys. Saved requested output is not confirmed active
output; counters are not audible latency. Use real paths and side effects, with
mocks only at existing production boundaries. Failed or missing preconditions
remain failures; never weaken the journey to obtain green. Redact private paths
before sharing; do not commit local evidence or recordings. Only publish evidence
when authorized.

## Cleanup

The helper runs cleanup in `finally`, including after a failed assertion. It
removes only its unique scratch directory, checks that it is gone and verifies
that `evidence.json` and `transcript.txt` survived. It bounds each owned CLI
process and kills only that process on timeout. It never starts the desktop.

For an owned desktop, use `stop` only after doctor confirms the same owned PID;
wait for that process to exit. On an unresponsive endpoint use the retained
`$desktop` process object to terminate only the process you started, then confirm
exit. Never kill by name or stop an unverified session. Restore changes and the
previous `KLICKY_SYSTEM_SOUNDS_DIR` value, remove only this run's disposable
account fixtures under the agreed scope, and retain evidence. If startup was
changed, restore its recorded prior state while ownership is still confirmed.
Run cleanup after failed iterations too; report cleanup failure explicitly.

## Helpers

[scripts/verify-pack.ps1](scripts/verify-pack.ps1) requires PowerShell 7 and Windows.
It is directly executable via `pwsh -NoProfile -File`, with `-Mode Doctor` or
`-Mode VerifyPack`, an optional absolute `-Binary`, and optional `-EvidenceRoot`.
From another working directory, use absolute helper/binary paths. It resolves
bundled fixture paths from its own directory, never from the current directory.

Keep this map current with `/maintain-verification-skill` from Cursor's pstack
plugin when commands or user entry points change. This skill does not install
that separate maintenance skill.
