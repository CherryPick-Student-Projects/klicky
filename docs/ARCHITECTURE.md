# Architecture

Klicky uses one resident process per user session. Linux/macOS retain their Unix daemon and service lifecycle; Windows has a native tray coordinator with separate input, audio and control adapters. Sound-pack preparation and mixer-facing types are shared. The library entrypoint selects the platform at compile time.

## Dependency inventory

Run `python3 -B scripts/dependency_inventory.py` from the repository root
with Python 3.9+ and the same Rust toolchain and host for both revisions.
Add `--json` for a diffable list of package versions and enabled features.
Cargo may need to download locked crates for the other targets.

The [inventory](../scripts/dependency_inventory.py) runs `cargo tree --locked`
with normal and build edges. Each row excludes its root and counts distinct
name/version pairs. A direct dependency reached through another path still
counts once as direct. Features are the union across occurrences, including
host build units. Different sources with the same name and version would
collapse into one entry. Keep the three manifests separate.

Snapshot at `cd58d3f` with Cargo 1.87 on a Windows x64 host

| Manifest | Target | Direct | Transitive only | Total |
| --- | --- | ---: | ---: | ---: |
| Application | Linux x64 GNU | 12 | 78 | 90 |
| Application | Windows x64 MSVC | 13 | 74 | 87 |
| Application | macOS x64 and arm64, each | 13 | 87 | 100 |
| Linux tray | Linux x64 GNU | 7 | 64 | 71 |
| Qualification tool | Linux x64 GNU | 6 | 39 | 45 |
| Qualification tool | Windows x64 MSVC | 7 | 62 | 69 |

Trace duplicate versions before proposing a removal. For example, run
`cargo tree --locked --target aarch64-apple-darwin -e normal,build -i core-graphics@0.19.2`
and repeat with `0.21.0`. The first comes directly from `rdev`, the second
through its `cocoa` dependency. Removing a root import cannot consolidate them.
These counts exclude system libraries and non-Cargo tools. Measure installed
size and compilation time separately.

## Explicit updates

`src/update/schedule.rs` is a pure, inactive foundation for future automatic
discovery: a 15-second startup gate, daily success cadence, bounded exponential
failure retries, server cooldowns and local request coalescing. Its caller supplies
suspend-inclusive monotonic time. `src/update/coordination.rs` adds a worker-only
cache/exclusion foundation. `src/config.rs` defines and serializes the persistent
`updates.automatic` preference (default true). No native helper calls coordination automatically yet, so checks still
require an explicit action. Native notification and shutdown integration follows
separately and must update the privacy/security statements before enabling requests.

The coordination lease holds OS-backed exclusion across a caller-owned bounded
check, rechecks the live preference and actual current executable's installation
route after acquiring ownership, and atomically publishes private, versioned
metadata separately from playback configuration. Coordination fails before
creating files without an absolute per-user data root; it never falls back to
the working directory. Windows denies sharing on the
persistent lock handle; Unix uses `flock`. Never unlink an owned lock to recover.
Dropping or crashing releases exclusion; a prepublished retry reservation prevents
automatic retry storms. A waiting manual caller reuses a completed result. Native
callers still coalesce their own in-flight work and own the 15-second startup gate,
network/subprocess deadline, cancellation, priority and confirmed worker shutdown.

UTC deadlines bridge restarts and suspend. Each admission translates validated
history into the scheduler's relative clock under exclusion. Backward wall-clock
changes re-anchor automatic eligibility to one hour and preserve the remaining
server cooldown; forward changes make a due check eligible once. The cache is
stored at second resolution; absolute deadlines round up so server guidance is
never shortened by discarding a fractional completion timestamp. The cache is
bounded to 64 KiB/16 contexts without eviction. Corrupt/unknown metadata recovers
checks with notifications suppressed rather than losing deduplication silently.
Windows CLI and desktop executables in one bundle share context. In-place upgrades
refresh the live installed version/route while retaining cadence and notice history.
Store package families, validated Scoop app roots and Homebrew Cellar app roots
stay stable across version directories. Other portable copies remain separate. Cached routes never
authorize a handoff. Current-executable detection remains the authority.

Newer-version notifications reserve submission before delivery and retain a
per-context maximum version. A crash can lose a notification. Guarantees depend
on retained metadata and describe at-most-once submission, never exactly-once
visible delivery. Cached GitHub release availability does not prove availability
in the Store or a package manager. This layer neither downloads nor installs.

The optional [Linux tray helper](LINUX_TRAY.md) is a separate Rust crate in `packaging/linux-tray`. It exports StatusNotifierItem/D-BusMenu through `ksni` and invokes the existing CLI asynchronously. It does not own input, audio, engine settings or engine lifetime. The default engine build and dependencies are unchanged.

`src/update.rs` supplies both CLIs and the Windows tray with stable-release checks and installation-channel detection. Checks use a bounded HTTPS curl request only after an explicit action. Windows tray network work runs on the metadata worker, away from input, audio and GUI callbacks. Confirmed updates are handed to the installation owner; source and unknown copies receive manual guidance. The update command never becomes a second package manager. Explicit checks also offer schema-versioned JSON; the shared Python bar client and Omarchy validate release facts independently of display wording. Compatibility retries are limited to a CLI that explicitly rejects the JSON flag, using the remaining original deadline.

Linux package-ownership probes share a two-second budget and the Unix command module's 64 KiB cap per output stream. Missing tools and ordinary non-owner responses retain manual-route fallback; a deadline or output-limit failure aborts the check with retry guidance rather than guessing the installation owner. The existing curl limits and installation-owner handoffs remain separate.

## Data flow

```mermaid
flowchart LR
    L[Linux evdev] --> U[Unix daemon]
    M[macOS event taps] --> U
    W[Windows Raw Input] --> C[Windows coordinator]
    P[OGG + JSON pack] --> S[Shared decoding / slicing / normalization]
    S --> PCM[Prepared PCM]
    PCM --> U
    PCM --> C
    U --> R[Rodio mixer]
    R --> LP[Linux Pulse protocol or ALSA output]
    R --> MA[macOS Rodio device]
    C --> A[Rodio mixer / Windows CPAL renderer]
    LP --> O[Speakers or headphones]
    MA --> O
    A --> O
```

## Module map

The shared `quiet` policy arbitrates independent manual Pause, session snooze and
microphone reasons inside the existing Unix playback owner and Windows coordinator.
Existing public Pause fields and installer preparation carry manual Pause only.
Playback additionally requires no quiet reason and the existing lifecycle, session
and audio gates. Reason changes and expiry clear voices and fence pending input.
No quiet state is persisted. The CLI exposes the live reasons and Snooze.
Microphone detection and desktop shortcut controls remain separate follow-ups.

`quiet::clock` reads suspend-inclusive boot time: Linux `CLOCK_BOOTTIME`, macOS
`mach_continuous_time` with the native timebase, and Windows `GetTickCount64`.
Only the existing engine loop owns expiry. It checks before input dispatch and
does not query a timer on the normal key path when snooze is inactive. Native
clock failures stop the Unix engine rather than silently changing timer semantics.

Typed quiet IPC supplies Status, atomic TogglePause, Snooze in integer minutes
(1 through 1440) and CancelSnooze. Windows protocol v1 retains every old shape;
only the new command receives the dedicated versioned quiet outcome. Older
servers reject this command, so future clients must report unsupported behavior
without emulating toggle through a status/read/write sequence. Old clients keep
their existing responses. Unix playback status also retains its manual Pause
field; consumers needing all reasons use the dedicated quiet response.

| Module | Responsibility |
|---|---|
| `src/main.rs` | Thin executable entrypoint into the platform-selected library CLI |
| `src/lib.rs` | Shared types and compile-time platform entrypoints |
| `src/quiet.rs` | Pure session quiet reasons and bounded snooze deadlines |
| `src/quiet/control.rs` | Typed quiet controls and versioned reason status |
| `src/quiet/clock.rs` | Native suspend-inclusive monotonic clock adapters |
| `src/cli.rs` | Linux/macOS CLI dispatch |
| `src/engine.rs` | Linux/macOS daemon lifecycle, bounded IPC/input dispatch and playback activation |
| `src/engine/settings.rs` | One bounded Unix preparation/persistence and PCM-retention worker, cancellation and commit ownership |
| `src/config.rs` | Shared configuration fields and defaults |
| `src/config/unix.rs` | Unix configuration persistence, pack roots and runtime paths |
| `src/lifecycle.rs` | Persistent ownership lock, runtime cleanup, bounded shutdown and IPC readiness |
| `src/service.rs` | systemd user service and macOS LaunchAgent management |
| `src/unix_command.rs` | Bounded native lifecycle and update-probe subprocess output, deadlines and process-group cleanup |
| `src/ipc.rs` | JSON commands over a Unix domain socket |
| `src/listener.rs` | Shared `KeyEvent` contract and platform backend selection |
| `src/listener/linux.rs` | Linux device discovery, evdev reading, key mapping, key-down filtering |
| `src/listener/macos.rs` | Standard macOS key capture through `rdev` |
| `src/media_keys.rs` | Supplementary macOS media-key event tap |
| `src/soundpack.rs` | OGG decoding, per-key slicing, capped peak normalization, PCM caching |
| `src/player.rs` | Shared PCM sources and Linux ALSA-only Rodio fallback |
| `src/unix_audio.rs` | Shared dispatch client, state publication, generation-aware PCM sources and shutdown signalling |
| `src/macos_audio.rs` | macOS output ownership, asynchronous controls, saved Core Audio selection and recovery |
| `src/macos_audio/devices.rs` | Core Audio UID enumeration and pinned output resolution |
| `src/native_sink.rs` | Shared Windows/macOS CPAL 0.18.2 renderer retaining the Rodio mixer |
| `src/linux_audio.rs` | Linux routing owner, saved selections, recovery and default-only ALSA fallback |
| `src/linux_audio/pulse.rs` | Native PulseAudio protocol client, also used with PipeWire-Pulse |
| `src/windows/runtime.rs` | Bounded Windows coordinator and confirmed component shutdown |
| `src/windows/runtime/activation.rs` | Typed transaction completion, playback activation and pack retirement on the coordinator |
| `src/windows/input.rs` | Passive Raw Input thread, per-device repeat tracking and bounded event delivery |
| `src/windows/audio.rs` | Windows output supervision and route recovery |
| `src/windows/audio/sink.rs` | Windows alias for the shared native renderer |
| `src/windows/transactions.rs` | Bounded asynchronous preparation, persistence and activation |
| `src/windows/control.rs` | Typed commands, delivery receipts and verified native process-exit waits |
| `src/windows/pipe.rs` | Current-logon protected local named-pipe transport |
| `src/windows/desktop.rs` | Native notification-area frontend, asynchronous controls and message loop |
| `src/windows/desktop/menu.rs` | Immutable menu snapshots and captured command identities across the native menu loop |
| `src/windows/desktop/pending.rs` | Bounded receipt admission, command-derived reply settlement and pending-state derivation |
| `src/windows/desktop/startup_worker.rs` | Owned asynchronous shortcut work and native exit confirmation before frontend teardown |
| `src/windows/session.rs` | Initial unlocked-session verification and lock, disconnect, power and logoff gating |
| `src/windows/cli.rs` | Windows CLI using verified control transport and ownership-guarded offline configuration |
| `src/windows/bundle.rs` | Cross-session bundle reader lease retained through process exit |
| `src/windows/startup.rs` | Per-user Startup shortcut ownership, atomic creation and exact-object removal |
| `src/windows/service.rs` | Background desktop launch and verified bundle-specific lifecycle |
| `src/bin/klicky-desktop.rs` | Windows GUI subsystem entrypoint; see the [Windows guide](WINDOWS.md) |

## Input backends

### Linux

Linux reads `/dev/input/event*` directly through `evdev`. This sits below Wayland and X11, so the same backend works in either desktop session.

At startup, Klicky:

1. Enumerates event devices.
2. Opens readable devices.
3. Keeps devices that advertise at least one mapped keyboard or media key.
4. Starts one blocking reader thread per selected device.
5. Emits only events with value `1`, the initial key-down value.

Release events (`0`) and kernel repeats (`2`) are ignored.

If any device reader ends or returns an error, the listener terminates the daemon with a failure status. The systemd unit restarts the process, which performs a fresh device scan instead of remaining alive without keyboard input.

The included udev rule adds `uaccess` only to devices tagged with `ID_INPUT_KEYBOARD=1`. Klicky itself remains unprivileged.

### macOS

Standard keys use `rdev`, which is backed by a macOS event tap. A second session-level event tap handles function-row media behavior on Mac keyboards. Both paths emit the same internal key names used by Linux. The supplementary listener in `src/media_keys.rs` owns its worker and callback context; its native adapter in `src/media_keys/macos.rs` owns the tap and run-loop source. It filters system-defined media-key presses, maps them to the shared function-key names and re-enables disabled taps using the named timeout and user-input reasons. Setup or recovery failure reports a diagnostic while ordinary-key playback continues. Native resources are invalidated and released on their owning thread, including partial setup failure; engine shutdown requests stop and joins that worker before releasing lifecycle ownership. A 100 ms run-loop interval makes stop durable even before the first activation. Restart Klicky to retry failed setup; there are no permission prompts or periodic creation retries. The engine applies the function-key gain adjustment within the configured volume limits; mute remains silent. macOS input permissions still apply.

### Windows

A message-only window on a dedicated thread receives passive Raw Input. Mapping tracks pressed keys per device and suppresses repeats. The callback sends bounded events without decoding audio, persisting settings or logging key names. The coordinator discards stale/obsolete events and disables capture when the session is inactive, locked or suspending.

The native tray frontend submits asynchronous controls. Sound-pack preparation and persistence run outside the coordinator and audio callback; activation follows successful preparation and persistence. Separate bounded input/control queues and reserved shutdown keep Quit responsive during load. Local control authenticates the current logon and retains the verified server process handle; a stop acknowledgement does not substitute for actual process exit.

## Sound-pack loading

Each pack contains one `sound.ogg` file and a `config.json` map of key names to `[start_ms, duration_ms]` ranges.

Loading a pack performs all expensive work up front:

1. Decode the complete OGG stream through Symphonia.
2. Convert timing ranges to interleaved sample offsets.
3. Copy each key slice into an independently shared buffer.
4. Raise quiet slices toward an 85 percent peak target.
5. Cap normalization gain at 6x.
6. Store slices in a hash map keyed by platform-neutral key names.

No decoding, filesystem access, or device initialization occurs on a keypress.

## Audio output

On the Linux ALSA-only fallback, Rodio 0.23 owns one `MixerDeviceSink`. Windows and macOS retain Rodio's PCM conversion and mixer with a native CPAL 0.18.2 output. Klicky attempts fixed output buffers in this order:

```text
256 frames -> 512 frames -> 1024 frames -> device fallback
```

Smaller buffers reduce control latency but are not supported equally by every backend. The fallback sequence preserves startup reliability without silently choosing a large default first.

Every keypress creates a lightweight source cursor over an `Arc<Vec<i16>>`. Samples convert to `f32` as the mixer consumes them. Multiple key sounds can overlap naturally.

Linux desktop playback uses `libpulse` directly with PulseAudio or PipeWire's PulseAudio server. The existing Rodio mixer feeds a per-application stream; no shell commands, global defaults, card profiles or ports are changed. Stable sink names identify remembered outputs. An explicit stream cannot be moved to another sink by server fallback policy. System-default mode resolves the server's current default and reopens when it changes.

A dedicated owner performs enumeration, settings persistence, stream setup and recovery. The daemon receives a cached mixer/status through a mailbox and discards input from before a route transition. Route generations cancel old voices; separate voice generations clear playback on Pause without making the current route obsolete. Pack/volume commands are rejected while a routing request is pending so they cannot overwrite the newly saved selection; callers can retry after it completes.

The native threaded-mainloop lock guards Pulse objects, operations and destruction. Its write callback only pulls prepared PCM into a bounded server buffer. Routing checks run every 250 ms and a bounded server-response probe runs once per second; failed connections retry once per second. Stream-write requests are not hardware-render heartbeats. The stream requests a 256-frame target, with a 128-frame minimum request, but the server negotiates actual buffering. These values do not establish audible latency. A first-start absent local server can use the original ALSA default; after a server has connected, failures stay silent and retry instead of switching stacks.

Windows uses a bounded voice pool. Endpoint-role notifications, stream errors and callback heartbeats drive recovery. Playback follows the default multimedia output or a remembered WASAPI endpoint and drops obsolete input during transitions.

macOS uses enumerated Core Audio devices so explicit choices remain pinned, even if the selected device was initially the default. Its worker owns stream creation/teardown and audio configuration saves. A bounded command queue keeps device work off the input/engine loop. A 250 ms health check observes default-route/configuration changes, stream errors and callback heartbeats; unavailable outputs retry at one-second intervals without fallback. Generation changes cancel old sounds, and the engine discards events predating a route transition. Manual Pause is independent of stream availability. Physical routing, typing feedback and idle resource qualification are required on real Macs; hosted builds alone cannot establish those properties.

The engine waits up to two seconds for an audio control request. If a native call is still running, the worker retains ownership of it and discards any expired routing change before saving. Volume and pack changes can proceed after cancellation. If a configuration save already started, the client receives a timeout and writes remain serialized until the save finishes. Check status after an uncertain save.

Unix pack decoding/normalization and volume persistence run on one settings worker. The engine activates a successful result, clears voices and fences older key events while preserving manual Pause. One outstanding settings change serializes with routing writes; preparation expires before it may claim a save. Once saving starts, timeout reports an unknown outcome and retains ownership until completion. Stop cancels preparation, clears playback and signals audio shutdown before joining workers. The engine retains the lifecycle lock until both workers exit; a filesystem operation already inside the kernel cannot be forcibly cancelled. Input admission is nonblocking with 256 pending key events, and IPC admission holds at most eight commands. Each loop processes at most eight commands and 64 key events. Overflow input is dropped and excess commands receive a busy response.

The Unix settings worker retains the active pack and up to two old packs. Pack activation replaces an engine handle, while the worker releases PCM only after the engine and mixer sources have released their references, including aliases within a pack. If all retirement slots are occupied, another pack switch receives a retryable busy response; volume, Pause, audio routing and Stop retain their existing admission rules. The worker sleeps while only the active pack remains and checks old references at 100 ms intervals during retirement. Shutdown closes audio and releases the engine's active-pack handle before draining completions and joining the settings worker, keeping final PCM reclamation on that worker.

Requested buffer sizes are not measured physical-to-audible latency.

## Concurrency

### Linux/macOS

```mermaid
flowchart TB
    MAIN[Main daemon loop]
    IPC[IPC accept thread]
    INPUT[Platform listener thread]
    DEV1[Linux device reader 1]
    DEV2[Linux device reader 2]
    AUDIO[OS audio callback thread]

    IPC -->|commands| MAIN
    INPUT --> DEV1
    INPUT --> DEV2
    DEV1 -->|key events| MAIN
    DEV2 -->|key events| MAIN
    MAIN -->|sources| AUDIO
```

The Linux/macOS main loop drains IPC and key-event channels, then sleeps for 500 microseconds. Input callbacks only map a key, capture an `Instant`, and send a channel message. Windows instead uses an event-driven coordinator with bounded work batches; its UI, startup worker, pack worker, input thread and audio renderer have explicit shutdown coordination.

### Windows

```mermaid
flowchart LR
    INPUT[Raw Input thread] -->|bounded key events| CORE[Event-driven coordinator]
    TRAY[Tray / CLI via local pipe] -->|bounded controls| CORE
    CORE -->|prepare and persist| PACK[Pack worker]
    PACK -->|prepared activation| CORE
    CORE -->|voices| MIX[Rodio mixer / CPAL renderer]
    SESSION[Desktop / session changes] --> CORE
```

Pack preparation and settings persistence stay outside the coordinator/audio callback. Session gating and generation changes invalidate obsolete input; output supervision handles route/stream recovery. The native frontend, startup worker, input and renderer participate in confirmed shutdown.

### Windows regression checks

Run `cargo test --locked --lib windows::` on Windows. The Windows portable core job runs these tests in the full suite. Check the named tests in the job log because other platforms compile out the Windows modules.

| Test module | Boundary exercised |
| --- | --- |
| `runtime::tests` | Reserved Stop with full queues, desktop transitions, event age and epoch, expiry, late completion, activation failure and pending receipts |
| `transactions::tests` | Candidate decoding before persistence, unreadable configuration and saved settings before activation |
| `control::tests` and `process` | Private named pipes, frame limits, peer identity, receipt loss, cancellation, lease lifetime and a child process exit |
| `startup::tests` and `package::identity_tests` | Temporary standalone shortcuts, edited and foreign entries, failed publication cleanup and Store startup policy |

These tests use temporary data, a separate endpoint and synthetic events. Qualify live input, audio, Store registration and actual sign-in separately using the [verification guide](../.agents/skills/verify-klicky/SKILL.md).

## Runtime files

Klicky uses the operating system's config directory through the `dirs` crate.

Linux typically resolves to:

```text
~/.config/klicky/config.toml
~/.config/klicky/sounds/
/usr/share/klicky/sounds/
$XDG_RUNTIME_DIR/klicky/klicky.pid
$XDG_RUNTIME_DIR/klicky/klicky.sock
```

User sound packs are searched before system packs. Duplicate names resolve to the user copy, while `klicky list` merges both locations into one sorted list.

The runtime directory uses mode `0700`. The PID and socket use mode `0600`. When an operating system does not expose a runtime directory, Klicky falls back to a private `run` directory under its application config directory.

macOS typically resolves under:

```text
~/Library/Application Support/klicky/
```

Windows EXE/ZIP installations store configuration/custom packs under `%LOCALAPPDATA%\Klicky`, with session-specific runtime ownership under `run\session-<id>`. Windows redirects newly created MSIX app data into the package's per-user data area; existing EXE data can remain in the host folder. See the [Store data lifecycle](WINDOWS_STORE.md#runtime-integration). Bundled packs resolve beside the executable, independently of its working directory. A retained `.klicky.bundle.lock` reader protects each active bundle through native process exit. The installer takes that marker exclusively before replacing/removing files; another logged-on session blocks mutation. The installer and its recovery behavior are described in the [Windows guide](WINDOWS.md).

## Known constraints

- Linux input devices are discovered at daemon startup. A newly added keyboard requires a daemon restart, while a lost reader causes a systemd-managed process to restart and rediscover devices.
- Linux desktop routing supervises its server connection and stream; macOS uses the shared native CPAL renderer with its own output worker. Physical device, suspend/resume and audible-latency qualification remain separate from virtual-server and build checks.
- Benchmark mode measures input callback to mixer dispatch, not microphone-observed audible latency.
- Windows support targets Windows 11 x64 interactive desktops. Windows 10, ARM64, remote sessions and secure desktops are outside the supported desktop scope. See the [measurement guide](BENCHMARKS.md) for the distinction between internal timing and audible latency.

## Further reading

For the development story behind the native input paths and audio-buffer choices, read [I Wanted Keyboard Sounds on Linux. Then I Fell Down the Audio Stack.](https://dev.to/muneer320/i-wanted-keyboard-sounds-on-linux-then-i-fell-down-the-audio-stack-3b1d). The [portfolio case study](https://muneer320.tech/projects/klicky/) follows the wider desktop and installation work.
