# CLI reference

[Field guide](https://klicky.muneer320.tech/guide.html#cli) · [Configuration](CONFIGURATION.md) · [Troubleshooting](TROUBLESHOOTING.md)

Use `klicky --help` or `klicky help COMMAND` to inspect the build you installed. Pick the command you need; you do not need to run every example.

## Quiet controls

**Unreleased.** With the engine running on Windows, Linux or macOS:

| Command | Effect |
| --- | --- |
| `klicky quiet status` | Read the confirmed quiet reasons. |
| `klicky quiet toggle-pause` | Toggle only manual Pause in one engine operation. |
| `klicky quiet snooze 15` | Start a 15-minute snooze or replace the previous deadline from now. Accepts 1–1440 whole minutes. |
| `klicky quiet cancel-snooze` | Clear only Snooze. Also succeeds if none is active. |

Every successful command prints the same JSON shape. For example, immediately after a 15-minute request:

```json
{"schema_version":1,"reasons":{"manual_paused":false,"snoozed":true,"microphone":false},"snooze_remaining_ms":900000}
```

Remaining time is `null` without a snooze. Resume clears manual Pause only.
Playback can stay quiet for another reason. The microphone field does not enable
a detector. Snooze is session-only and leaves volume and startup settings alone.

These commands never start an engine. A stopped, incompatible or unresponsive
engine produces a nonzero exit with diagnostics on stderr. If a change times out,
run `klicky quiet status` before retrying. A second toggle could undo the first.

## Configuration and sound locations

**Unreleased.** Run `klicky paths` to find the settings file and sound folders,
even with Klicky stopped. It does not load settings, create directories, contact
the engine or check whether the displayed files exist. Paths can include your
account name. Redact them before sharing output.

Use `klicky paths --json` for scripts. Schema version 1 contains:

| Field | Meaning |
| --- | --- |
| `schema_version` | Integer `1`. |
| `config_file` | Configuration file used by the platform resolver. |
| `user_sounds_dir` | First location searched for sound packs. |
| `bundled_sounds_dirs` | Remaining search directories in order. Can be empty on macOS. Includes the system sounds override when set. |
| `package_private_root` | Store destination for new data, otherwise `null`. |
| `legacy_roots` | Shared locations that may retain pre-Store files, otherwise an empty array. |

On Windows, the first two paths are logical paths. For a [Store installation](WINDOWS.md#files-and-custom-sounds),
look for new `config.toml` and `sounds` entries under the package-private root.
Older files may still be in the shared folder. The command does not inspect
individual files to determine which copy Windows will read.

The [platform defaults](CONFIGURATION.md) apply unless overridden.
`KLICKY_SYSTEM_SOUNDS_DIR` must be absolute on Windows. If resolution fails or
a path cannot be represented as Unicode in JSON, the command exits nonzero
without writing partial JSON.

## Fish shell completions

Linux and macOS users can optionally copy the static completion file from a
Klicky source checkout into Fish's per-user completion directory. From the
checkout root, run these commands in Fish:

```fish
mkdir -p ~/.config/fish/completions
cp packaging/completions/klicky.fish ~/.config/fish/completions/klicky.fish
```

If you set `XDG_CONFIG_HOME`, use `$XDG_CONFIG_HOME/fish/completions` instead.
Fish loads the file automatically when you complete `klicky`. For a one-session
preview without installing it, run `source packaging/completions/klicky.fish`.
Try `klicky au<Tab>` and `klicky service autostart <Tab>`.

Static completions cover Unix commands and flags without running Klicky or
accessing the network. Enter pack names, volumes and device IDs yourself.
Backend suggestions are OS-specific; Windows is not covered.

To remove the installed copy, run
`rm ~/.config/fish/completions/klicky.fish` (adjust for `XDG_CONFIG_HOME` if set),
then start a new Fish session. No application or shell-startup file is changed.
Refresh the copy after upgrading Klicky. Contributors changing `src/cli.rs` or
`AudioCommand` in `src/audio.rs` should update the static command tree and check:

```fish
fish -n packaging/completions/klicky.fish
source packaging/completions/klicky.fish
complete -C 'klicky audio '
complete -C 'klicky audio select --backend '
complete -C 'klicky service autostart '
```

## Which build do you have?

The examples describe [v0.9.0](https://github.com/Muneer320/klicky/releases/tag/v0.9.0). Run `klicky --version` to check your installed build, and `klicky help COMMAND` to check its options. Older releases can expose fewer commands. [Release notes](https://github.com/Muneer320/klicky/releases/tag/v0.9.0) record the platform qualification and remaining limits.

## Find the executable

- Linux package: `/usr/bin/klicky`.
- Linux/macOS source installer: `~/.local/bin/klicky`; add `~/.local/bin` to your shell PATH if desired.
- Windows installer: `%LOCALAPPDATA%\Programs\Klicky\klicky.exe`. v0.8.0 installers add that folder to your user PATH. Use the full path with the older v0.7.0 installer. If a new PowerShell window still uses the old PATH, see [Windows terminal setup](WINDOWS.md#everyday-controls).
- Windows portable: `klicky.exe` inside the extracted bundle, alongside `klicky-desktop.exe` and `sounds`.
- Microsoft Store or Scoop: `klicky` in a new terminal. For a missing Store alias, check **Settings → Apps → Advanced app settings → App execution aliases**.

Standalone installer PowerShell example:

```powershell
& "$env:LOCALAPPDATA\Programs\Klicky\klicky.exe" status
```

The examples below use `klicky`, which works directly with Microsoft Store or Scoop. For a standalone Windows installation, substitute the installed invocation above or `.\klicky.exe` from the portable folder.

## Updates

The update commands are available from v0.7.0. Checks contact GitHub only when requested; no keyboard events or preferences are sent. Store and package-manager availability can lag behind GitHub. Source, portable and unrecognized installations receive manual guidance. See [update behavior and supported routes](INSTALLATION.md#centralized-update-command).

```powershell
& "$env:LOCALAPPDATA\Programs\Klicky\klicky.exe" update --check
```

<a id="structured-update-check-unreleased"></a>

### Structured update check

`klicky update --check --json` prints one JSON object on success. `--json` requires
`--check` and cannot be combined with `--yes`. Existing human-readable output is
unchanged; a failed check exits nonzero with a diagnostic on stderr.

Schema version 1 contains `schema_version`, `installed`, `latest`, `newer`, `route`
and `summary`. Versions are stable three-part numbers. `newer` compares the GitHub
stable release to this build; it does not confirm package-manager or Store
availability. `route` is one of `store`, `standalone`, `scoop`, `homebrew`, `apt`,
`pacman` or `manual`. `summary` is display text; consumers use the other fields for
meaning and must not parse its English wording. Unknown schema versions are errors.

```json
{"schema_version":1,"installed":"0.8.0","latest":"0.9.0","newer":true,"route":"apt","summary":"Display guidance from the installation owner"}
```

Waybar, i3blocks, Polybar and Omarchy request structured checks. They use the older
text check only after the CLI explicitly rejects `--json` as unsupported, within
the original request deadline. Invalid JSON, network failures and timeouts never
trigger a fallback check. Older adapters can keep using the unchanged text command.
Neither form starts an installer or changes playback.

## Common commands

| Command | What it does |
|---|---|
| `update --check --json` | Read-only schema-versioned result (v0.9.0 and later) for automation. |
| `update --check` | Explicitly check the latest stable release and display the installation channel. |
| `update` | Explain and confirm the installation-specific update handoff. `--yes` accepts the handoff, not installer terms or completion. |
| `list` | List available user and system/bundled sound packs. |
| `switch NAME` | Request a live pack change, or save it for the next start if stopped. |
| `volume LEVEL` | Set a finite value from `0.0` to `1.0`; zero mutes playback. |
| `status` | Show current configuration and responsive live state. |
| `start` | Run the engine in the foreground. Stop the managed instance first. |
| `stop` | Stop the current instance and wait for confirmed process exit. |
| `pause` | Silence playback for this session without stopping the process. |
| `resume` | Resume sounds without replaying paused events. |
| `service enable` | Register login startup and start now. |
| `service disable` | Disable owned login startup and stop now. |
| `service start` | Start this session without changing login startup. |
| `service stop` | Stop this session while keeping login startup. |
| `service status` | Inspect startup and running state. |
| `--help` / `--version` | Show available commands or the build version. |

```bash
klicky list
klicky switch eg-oreo
klicky volume 0.5
klicky status
```

A successful live pack/volume command confirms the change was prepared, saved and applied. An error or timeout means the change is not confirmed; inspect status and logs before retrying. Use controls rather than editing configuration while the app runs.

On Linux and macOS, text output preserves small nonzero volume values; JSON volume remains numeric.

Service commands manage systemd user units on Linux, LaunchAgents on macOS and a per-user desktop app on Windows. Store installations use a Windows startup task; standalone installations use an owned Startup shortcut. They do not install an elevated Windows service. Windows can independently disable or defer login startup.

## macOS Shortcuts for Pause and Resume

Use the built-in macOS Shortcuts app to run the existing Pause and Resume CLI commands without opening a terminal.

### Find the Klicky executable

For a source installation, the executable is `~/.local/bin/klicky`.
Check that it is available by running the following command in Terminal:

```bash
"$HOME/.local/bin/klicky" --version
```

For a Homebrew installation, run `command -v klicky` in Terminal to find the
installed executable. Use its full path in the scripts below instead of the
source-install path.

Shortcuts may not inherit your interactive shell's PATH. Use the appropriate
installed executable path rather than relying on the bare `klicky` command.

### Create the shortcuts

1. Open the Shortcuts app on macOS and create a new shortcut named
   **Klicky Pause**.
2. Search for the **Run Shell Script** action and add it to the shortcut.
3. If scripting actions are disabled, open Shortcuts settings, select
   **Advanced** and enable **Allow Running Scripts**. Only run scripts you
   trust.
4. Set the shell to `zsh` and leave **Run as Administrator** unchecked.
5. Enter the following script:

   ```bash
   "$HOME/.local/bin/klicky" pause
   ```

6. Create a second shortcut named **Klicky Resume** with the same action and
   shell settings, using this script:

   ```bash
   "$HOME/.local/bin/klicky" resume
   ```

Run each shortcut using its Play button. A successful action may not display
a message in Shortcuts.

### Assign optional keyboard shortcuts

Open each shortcut's Details panel and select **Add Keyboard Shortcut**.
Choose key combinations that do not conflict with existing macOS or application
shortcuts. For example:

| Shortcut | Example keyboard combination |
| --- | --- |
| Klicky Pause | Control + Option + Shift + P |
| Klicky Resume | Control + Option + Shift + R |

If the keyboard shortcut is not triggered, open the shortcut's Details panel
and reassign the keyboard shortcut. Choose a combination that is not reserved
by macOS or another application, then try it in an application such as TextEdit.

### Verify playback and troubleshoot

With Klicky running, execute the Pause shortcut and check the confirmed
playback state in Terminal:

```bash
"$HOME/.local/bin/klicky" status
```

On v0.9.0 and later, the status should report `playback: paused`. Execute the
Resume shortcut and check again for `playback: running`. For v0.8.0, use
`status --json` to inspect the confirmed Pause state.

Check login startup separately with:

```bash
"$HOME/.local/bin/klicky" service status
```

Pause and Resume do not change the sound pack, volume or login startup
settings. Resume clears manual Pause; playback may remain silent if the volume
is muted, the audio output is unavailable or another quiet reason is active.

The shortcuts do not start a stopped engine. If Klicky is stopped or
unresponsive, do not interpret a completed shortcut as confirmation of a
playback change. Inspect the service status and resolve any errors before
retrying.

If you want to start Klicky for the current session without changing login
startup, use the installed executable path. For a source installation, run
the command below. For Homebrew or another managed prefix, replace
`"$HOME/.local/bin/klicky"` with the quoted full executable path identified
earlier:

```bash
"$HOME/.local/bin/klicky" service start
```

If ordinary keys remain silent despite a running engine, see
[macOS troubleshooting](TROUBLESHOOTING.md#macos).

Use the actual installation path in the verification commands if Klicky was
installed through Homebrew or another managed prefix.

### Remove the shortcuts

To remove a keyboard assignment, open the shortcut's Details panel, click
the **Run with** field and press Delete. To remove the actions entirely,
delete **Klicky Pause** and **Klicky Resume** from the Shortcuts app.

Removing these shortcuts does not uninstall Klicky, stop its engine or change
login startup.

## Audio-output controls

Release v0.8.0 supports Windows WASAPI, macOS Core Audio and Linux PulseAudio/PipeWire-Pulse output selection. The running adapter advertises its supported operations. ALSA-only fallback playback remains system-default-only; it cannot enumerate or select devices.

`klicky audio status` prints the running engine's confirmed audio state as JSON. It reports the requested policy, active endpoint when identifiable, output availability, manual pause and supported operations. It never substitutes saved settings for a live response. Existing `status`, `status --json` and Windows diagnostics retain their formats.

| Command | Behavior |
|---|---|
| `audio status` | Query audio state without opening a new stream or changing settings. |
| `audio follow-default` | Save system-default output policy, preserving pack, volume, pause and startup. Works offline for the next start too. |
| `audio retry` | Request recovery on a running Windows, macOS or Linux engine. Check `audio status` for availability afterward. Retry preserves manual Pause. |
| `audio outputs` | Enumerate outputs when the platform adapter advertises `can_enumerate`. |
| `audio select --backend BACKEND --id ID` | Request a backend-scoped opaque device ID when `can_select` is true. |

Windows supports remembered WASAPI output selection. `audio outputs` returns JSON with `devices`, the current `default_id` when available, and a conservative `suggested_speakers_id` when driver metadata identifies one. Copy an ID into `audio select --backend wasapi --id "ID"`; selection also works while stopped and applies at the next start. Choosing an output affects Klicky alone. `audio follow-default` restores normal Windows routing.

Selection confirms the saved/requested policy, while the audio worker opens the stream asynchronously. Check `audio status` for the confirmed active endpoint. If a remembered device disappears, Klicky waits silently for that exact ID and reconnects when it returns. It never falls back to another output, and reconnection never clears manual Pause. A new unavailable/invalid selection is rejected without replacing the preference. On a timeout, check status before retrying because the persistence outcome may be uncertain.

On Linux, PipeWire's PulseAudio server and PulseAudio support remembered output selection through the same commands:

```sh
klicky audio outputs
klicky audio select --backend pulse-audio --id 'SINK_ID'
klicky audio status
```

Copy the sink's `id` from the list, including on PipeWire. The saved backend is `pulse_audio`; `pulse-audio` is its CLI spelling. Sink names are used instead of temporary numeric indexes or display names. Selection affects only Klicky, leaving other applications and the system default alone. System-default mode follows changes to the desktop server's default sink. The Linux adapter does not guess which device is the laptop speaker.

If no local PulseAudio-compatible server exists at first startup, Linux retains ALSA system-default playback. This fallback cannot enumerate or select desktop outputs and reports no active device ID. It is not used when a remembered output disappears or a previously connected server fails. `audio retry` probes the server again and otherwise reopens the ALSA default. A configured `PULSE_SERVER` is respected without falling back around a connection failure. Native PipeWire node IDs and raw ALSA device selection are not supported.

Linux output enumeration is limited to 64 devices and a 12-KiB JSON list. An oversized list makes `audio outputs` fail, but playback and selection of a known sink ID query that sink directly and remain independent of those list limits.

macOS v0.8.0 also supports `audio outputs`, `audio select --backend core-audio --id "ID"`, `audio follow-default` and `audio retry`. IDs come from Core Audio's stable device UID, not the displayed name. Enumeration and selection work while stopped; retry requires a running engine. A selected device is pinned even if it was the system default when selected. If it disappears, Klicky waits silently and reconnects to that same ID. Pause, volume and sound pack remain separate from output availability. Device work runs on a background worker; an accepted selection confirms saved preferences, not that the stream is already available. Use `audio status` to inspect recovery. The matching macOS helper exposes these controls in **Audio Output** while the engine is running; the CLI also supports stopped-engine enumeration and selection.

Audio JSON schema version 1 contains `requested` (`mode: system_default` or `mode: device` with `backend` and `id`), `active`, `availability`, `manual_paused`, `can_select`, `can_enumerate` and `can_retry`. `requested` is null while preferences have not yet loaded. Availability is `initializing`, `available`, `unavailable`, `recovering` or `inactive`; it is independent of manual pause. `active` is null when no endpoint can be confirmed, including Unix backends that cannot identify their desktop-server route. An open Unix stream is not a measured end-to-end audio-health check. Windows reports the confirmed WASAPI endpoint ID and its display name when available.

IDs are opaque, backend-scoped and case-sensitive. Never select by enumeration index or display name: names can repeat. Unsupported, invalid or failed requests must not trigger a fallback to another device. Requests use the existing bounded control transport. Linux supervises its connection and route on a separate audio worker; status queries read the cached state. An older engine cannot serve the new audio commands and needs an upgrade.

## Linux/macOS helper controls

**macOS helper (v0.9.0 and later):** the menu's **Check for updates** action runs `klicky update --check` on demand. It shows the CLI's version and installation-channel guidance without starting an update; an unavailable network or older CLI is reported in the menu. Playback controls remain available during the check.

**Linux/macOS CLI (v0.9.0 and later):** plain `klicky status` shows `playback: running` or `playback: paused` with the confirmed pack and volume. Running describes the playback state. A muted volume or unavailable output can still leave the engine running. When stopped, the pack and volume are labeled as saved settings for the next start. If playback cannot be confirmed, the command shows `playback: unknown` and omits the pack and volume. A failed playback query after a successful responsiveness check also returns an error.

These text-status changes are in [#284](https://github.com/Muneer320/klicky/pull/284); the macOS menu update action is in [#280](https://github.com/Muneer320/klicky/pull/280). Both are included in v0.9.0. In v0.8.0, use `status --json` to inspect the confirmed Pause state.

`status --json` emits schema version 1 with `running`, `process_exists`, `paused`, `sound_pack`, `volume`, `packs` and `autostart`. Its initial responsiveness probe waits up to 200 milliseconds. A matching live reply is followed by a playback-state request with a three-second deadline; a failed, invalid or unsupported response to that request is an error rather than saved preferences. If the initial probe receives no matching reply, pack and volume come from saved preferences and `paused` is false. Saved configuration is read only in that case, so a malformed file does not block JSON status while a live daemon answers. A live process that does not answer is reported as `running: false, process_exists: true`.

`service autostart enable` and `service autostart disable` change login startup without starting, stopping or resuming the current daemon. Existing `service enable` and `service disable` keep their start/stop behavior.

Pause is independent of volume and login startup, and resets on a daemon restart. It cancels active and queued sources. Resume discards input captured before the resume transition. Muting with `volume 0` keeps the daemon active.

## Offline pack validation

On Linux and macOS, run `klicky validate-pack DIRECTORY` to check a directory
with `config.json` and `sound.ogg`. The command prints a plain success line or
exits nonzero with a path-specific error. It works with Klicky stopped and
does not start the engine or modify configuration or the pack.

On macOS, validate only a stable local copy in a private directory. Make sure
nobody can replace the files or any part of their path during validation.
Under these conditions the check opens no audio or input devices. If a device
node replaces a regular file between the metadata check and open, its open
handler can run before the validator detects the change.

By default the check preserves the Unix loader's [format and slice rules](SOUND_PACKS.md#range-validation-and-platform-limits).
Its offline budget is 1 MiB for JSON, 32 MiB for encoded audio, and 256 MiB each
for decoded and prepared 16-bit samples. Before decoder initialization, the
validator limits Vorbis codebooks to a combined 1,048,576 entries and
8,388,608 expanded lookup values (32 MiB of floats).
Both input files must be regular files rather than symbolic links. On Linux the
validator uses `/proc/self/fd` to read the file it checked.
These limits apply to this command. See [Windows-only controls](#windows-only-controls)
for the released Windows validator and its stricter format checks.

Use `klicky validate-pack --bounded DIRECTORY` to test the proposed
[Unix playback policy](SOUND_PACKS.md#experimental-unix-playback-policy-415)
before enabling it. This flag works in a default Linux or macOS build. It
reports the key count and the decoded and prepared PCM byte counts. If a
check fails, the command prints the reason and exits nonzero. Neither form
changes playback policy or selects the pack.

## Windows-only controls

| Command | What it does |
|---|---|
| `retry-audio` | v0.7.0 reopens the default multimedia output. v0.8.0 reopens the requested output, preserving its selection and manual pause. |
| `diagnostics` | Read aggregate input/playback counters. No typed text or microphone recording. |
| `validate-pack DIRECTORY` | Available from v0.9.0. Check a sound-pack folder (`config.json` and `sound.ogg`) with the same bounded loader the app uses. Prints a plain success line, or exits nonzero with the error. It works with Klicky stopped and does not open audio, capture keys, change settings or modify the pack. |
| `service start --paused` | Launch a new background desktop instance paused. Does not pause an existing one. |

This example requires Windows v0.9.0 or later.

```powershell
klicky validate-pack "C:\Users\me\My Sounds\my-pack"
```

Success means the pack loaded and decoded within the existing limits; it says nothing about how it sounds or about audio output hardware.

Windows foreground `start` also accepts:

| Flag | Meaning |
|---|---|
| `--paused` | Start without sounds. |
| `--seconds N` | Bound the session to 1–3600 seconds. |
| `--benchmark` | Print aggregate internal dispatch diagnostics at exit, without key names. |

See [Windows diagnostics and recovery](WINDOWS.md) for counter meanings and bundle ownership. Hidden installer-preparation hooks are implementation details, not everyday commands.

## Linux/macOS benchmark mode

```bash
klicky start --benchmark
```

This prints mapped key names and internal timing. Use only with controlled input; do not type passwords or private text. It does not measure physical keypress-to-audible latency. Windows-only `retry-audio`, `diagnostics`, `--paused` and `--seconds` are not Unix CLI features.

[Measurement guide](BENCHMARKS.md) · [Architecture](ARCHITECTURE.md)
