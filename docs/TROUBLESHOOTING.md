# Troubleshooting

[Back to README](../README.md) · [Installation](INSTALLATION.md)

## Quick diagnosis

Start with `klicky status`. On Linux and macOS, the playback line shows whether the daemon is running, paused, stopped, or unable to confirm playback. Older builds without that line provide the live Pause and volume fields in `klicky status --json` when `running` is `true`. If the command is missing, [find the executable for your installation](CLI.md#find-the-executable). Headphones and laptop speakers are useful comparisons when diagnosing a route-specific problem.

| What you see | What to check next |
| --- | --- |
| Klicky is running and **Paused** | Use **Resume** or `klicky resume` when you want sound again. [Playback commands](CLI.md#common-commands) |
| Volume is **0** | Raise it to a low audible level. If Klicky is also paused, resume separately. [Volume and Pause](CLI.md#common-commands) |
| The engine is stopped or playback is unknown | If the engine is stopped, use `klicky service start` for this session. For `playback: unknown` or an unresponsive process, check `klicky service status` and the platform steps below before trying to start it again. [Service commands](CLI.md#common-commands) |
| Klicky is running, unpaused and above zero, but the output is unavailable | Check the intended device in the system sound settings. On a build with `klicky audio status`, check the requested output and its availability. If a remembered device is missing, reconnect it or choose an available output. **Retry audio** preserves Pause on these builds. [Output support by platform](CLI.md#audio-output-controls) |
| The tray icon, menu or bar item is missing | Check `klicky status` first. If the engine is running, check for a hidden icon or reopen the configured helper. See [Windows](WINDOWS.md#everyday-controls), [macOS](#macos), [Omarchy](OMARCHY.md#troubleshooting) or [Linux tray compatibility](LINUX_TRAY.md#desktop-compatibility-and-qualification), including [GNOME extension checks](LINUX_TRAY.md#gnome-shell). |

**Resume** clears manual Pause. **Start/Stop** controls the engine for this session. **Quit** in the macOS menu or optional Linux tray closes the helper and leaves the engine running. **Quit** in the Windows tray exits Klicky. Login startup controls what launches at sign-in. Use Start/Stop for the current session instead of `service enable` or `service disable`, which also change startup.

The [v0.8.0 release](https://github.com/Muneer320/klicky/releases/tag/v0.8.0) includes the `audio` command group and matching output pickers. Older v0.7.0 installations have the basic playback controls. The optional Linux tray is a separate source helper that requires a compatible tray host. GNOME compatibility is tracked in [#204](https://github.com/Muneer320/klicky/issues/204).

## Windows

<details>
<summary><strong>No sound or some typing sounds are missing</strong></summary>

Check the tray state, pack and volume. Check **Audio output** for the selected route. A disconnected remembered device stays selected and silent; reconnect it, select another output, or choose Follow system default. **Retry audio** reopens the requested device without clearing Pause. For Microsoft Store or Scoop, run `klicky status` and `klicky diagnostics` in a new terminal. With the standalone installer, use:

```powershell
& "$env:LOCALAPPDATA\Programs\Klicky\klicky.exe" status
& "$env:LOCALAPPDATA\Programs\Klicky\klicky.exe" diagnostics
```

Diagnostics reads aggregate counters from the running app. Compare reports from the same process before and after the problem; it does not record what you type. Share the build, output route, approximate time and report in an issue if useful. Older previews need an update before they support the command. [Counter meanings](WINDOWS.md#diagnostics)

Firmware-only Fn actions and some vendor media keys may not send a supported keyboard event. Random omissions from ordinary typing are worth reporting even if restarting helps.

</details>

<details>
<summary><strong>Klicky takes a while to appear after signing in</strong></summary>

Windows can defer Startup-folder apps while the system is busy. Open Klicky from Start to use it sooner, then Resume if it opens paused. Check **Start with Windows** in the tray and **Settings → Apps → Startup** if it never appears.

[Microsoft explains startup deferral](https://jpwinsup.github.io/blog/2025/11/13/Performance/SlowResponse/AutoRunDelayOnWin11/). Klicky does not change the system-wide setting for other apps.

</details>

<details>
<summary><strong>Installer or update fails</strong></summary>

Close Klicky in other signed-in sessions and retry. Do not force-replace a running bundle. If the installer retained a recovery folder under `%LOCALAPPDATA%\KlickyInstaller\recovery`, keep it until recovery is complete. [Installation and recovery](WINDOWS.md#installation-and-recovery)

</details>

<details>
<summary><strong>Windows Security blocks Klicky</strong></summary>

For Store installations, update through Microsoft Store and check Windows Security for any specific detection. The Store-delivered MSIX is signed; standalone EXE/ZIP downloads remain unsigned. Signing does not exempt an app from malware scanning.

Stop setup if Windows Security reports a threat. Keep protection enabled; do not add an exclusion or restore a quarantined file just to finish installation. An unsigned-app reputation warning and an antivirus threat detection require different investigations.

The Windows install command reports whether the installer failed to open, installation failed, or startup failed after installation. A completed wizard does not mean Klicky started successfully. For a blocked launch or missing control executable, check **Windows Security → Protection history** before retrying. The helper includes the Windows launch error or process exit code when available, and the installer log path after setup runs. A missing file alone does not prove a security detection; if Protection history shows none, repair with the official installer. For a startup timeout, check the tray and current status before retrying.

The installer log covers setup, not the later startup command. If startup exits with an error and no security product reports a threat, run the installed CLI visibly to read its diagnostic output:

```powershell
& "$env:LOCALAPPDATA\Programs\Klicky\klicky.exe" service start
```

Note the Klicky build and detection name, and contact the maintainer through the [security reporting guide](../SECURITY.md). Keep full protection-history logs private. A suspected incorrect detection can be submitted to [Microsoft for analysis](https://www.microsoft.com/en-us/wdsi/filesubmission); it needs confirmation before being treated as a false positive.

</details>

<details>
<summary><strong>Removal reports a missing registration or control executable</strong></summary>

If you installed through Microsoft Store, quit Klicky and remove it through **Settings → Apps → Installed apps → Klicky**. The script below handles standalone installer copies. Back up custom packs before Store uninstall or Reset, which clear package-private data.

Use the current [Windows removal helper](https://klicky.muneer320.tech/uninstall.ps1) in PowerShell under the account that installed Klicky. It reads the current user's Windows registration directly. Registry access errors are reported rather than treated as an absent installation. If registration is missing, the helper can use a current installer-owned copy's local uninstaller after checking its identity, matching removal data and paths. The native uninstaller still stops Klicky and removes its owned startup entry; the helper does not delete application files itself. Portable copies and incomplete or ambiguous installer copies need the separate portable removal steps or installer repair.

Older preview uninstallers need `klicky.exe` to stop the app and remove login startup. If it is missing, quit Klicky in every signed-in session and repair with the current installer first. The updated installer and uninstaller can recover an inactive, installer-owned bundle without executing the missing CLI. Edited or foreign startup shortcuts are preserved. Check **Windows Security → Protection history** before repair; keep protection enabled and resolve any detection first. Do not restore a quarantined executable just to uninstall. Settings and custom packs remain untouched after a failed removal.

</details>

## macOS

<details>
<summary><strong>A selected audio output is unavailable</strong></summary>

In v0.8.0, `klicky audio status` shows the requested device and confirmed output. If the selected device disconnects, Klicky waits for it rather than unexpectedly playing through speakers. Reconnect it, use `klicky audio retry`, or choose normal system routing with `klicky audio follow-default`. Recovery does not undo Pause; use `klicky resume` when ready.

Use `klicky audio outputs` to list current Core Audio IDs and `klicky audio select --backend core-audio --id "ID"` to choose one. Re-pairing or recreating an aggregate device can change its ID. Some Macs expose wired headphones and speakers as one route, so they cannot always be chosen separately. These controls require no virtual audio driver or additional microphone permission; existing keyboard-access permissions still apply.

</details>

<details>
<summary><strong>No key sounds</strong></summary>

For silent ordinary keys, check **System Settings → Privacy & Security → Input Monitoring**. If needed, use **+** to add the actual executable: `~/.local/bin/klicky` for a source install, or the executable reported by `brew info klicky`. A development copy under `target/release` has its own permission. If macOS prompts for **Accessibility** or **Device Control and Data Access**, use the same installed file.

Restart after changing permission. The commands below are for a source install. If you installed through Homebrew, run the same commands with Homebrew’s `klicky` launcher on your `PATH`.

```bash
~/.local/bin/klicky service stop
~/.local/bin/klicky service start
~/.local/bin/klicky status
```

If only supplementary media/function-row keys are silent, check the daemon diagnostics for `Supplementary media-key listener unavailable`. The message names the failed setup or recovery stage; it does not establish that permission was denied. Ordinary-key playback can continue. Check permissions for the installed executable if needed, then restart Klicky to retry. No automatic permission prompt or setup retry is performed.

A responsive service and an available stream confirm process and audio state. Check ordinary typing separately to verify keyboard access. Apple documents how [Input Monitoring controls keyboard access](https://support.apple.com/guide/mac-help/mchl4cedafb6/mac).

Check pack, volume and the files under `~/Library/Application Support/klicky/sounds`. [Media and function keys](ARCHITECTURE.md#macos) use a separate input path.

</details>

<details>
<summary><strong>Menu bar control is missing, or the app will not start</strong></summary>

```bash
~/.local/bin/klicky service status
launchctl print "gui/$(id -u)/dev.klicky.daemon"
launchctl print "gui/$(id -u)/dev.klicky.menu"
```

Rerun the menu installer if `~/.local/bin/klicky-menu` or its LaunchAgent is missing. To reopen an installed helper:

```bash
launchctl kickstart -k "gui/$(id -u)/dev.klicky.menu"
```

Quitting the helper closes only the menu; it does not stop the daemon. LaunchAgents throttle repeated failed launches to 30 seconds. To see the underlying error directly:

```bash
~/.local/bin/klicky service stop
~/.local/bin/klicky start
```

Use another Terminal for `~/.local/bin/klicky stop`, then `~/.local/bin/klicky service start` when done.

</details>

## Linux

### GNOME tray icon or menu is missing

First separate the tray controller from the audio engine:

```sh
klicky status
pgrep -a klicky-tray
gnome-extensions list
gnome-shell --version
```

- If `klicky status` reports the engine stopped, start it for this session with `klicky service start`. A missing icon does not itself mean the engine stopped.
- If `klicky-tray` is absent, launch **Klicky controls** from the application menu if installed. To install the optional helper, follow the [Linux tray guide](LINUX_TRAY.md#build-and-install), then launch it from that menu; installation does not start it. For a visible terminal session, run the installed helper directly: `~/.local/bin/klicky-tray --cli "/absolute/path/to/klicky"` (replace the CLI path with the executable used by your installation).
- If the helper is running but its icon is absent, check whether the GNOME session has an enabled, compatible **AppIndicator and KStatusNotifierItem Support** extension. Your distribution may already package or enable one; check its GNOME integration documentation before installing anything.
- If the extension is missing, disabled or marked incompatible, follow your distribution's supported extension installation/update instructions only if you choose to. Compare its supported GNOME versions with `gnome-shell --version`, then sign out and back in if the extension requires a session restart.
- If the icon appears but the menu does not open or actions do not update, stop only the existing tray helper before relaunching it in a terminal. If the menu works, choose **Quit tray helper (keep playback)**. If it does not, stop the helper process for your user with `pkill -TERM -x klicky-tray`, then confirm it has exited with `pgrep -a klicky-tray` (no output means it is stopped). This does not stop the engine or change its login-startup preference. Now run the direct-run command above and inspect its output. The application-menu launcher uses `Terminal=false`, so it does not show terminal output. Check the engine separately with `klicky status`; a visible icon is not proof that the engine is responsive.

Do not install a GNOME extension or rewrite GNOME settings as an automatic troubleshooting step. The shared helper has not been qualified on every GNOME release or extension version. See the [GNOME validation checklist](LINUX_TRAY.md#gnome-shell) and report the distribution, GNOME Shell version, session type, extension/version and helper version when asking for support.

<details>
<summary><strong>No input or sound</strong></summary>

```bash
klicky status
klicky list
systemctl --user status klicky.service
journalctl --user -u klicky.service -n 50 --no-pager
```

For input permission problems, confirm the keyboard-only udev rule was installed, then log out and back in to refresh access. Newly connected keyboards may need `systemctl --user restart klicky.service` because the Unix listener discovers devices at startup. For audio problems, check the selected pack, volume and your ALSA/PipeWire output.

Klicky v0.8.0 exposes `klicky audio status` and `klicky audio outputs` for PulseAudio and PipeWire-Pulse. A disconnected remembered output stays selected and silent. Reconnect it, choose another listed sink with `audio select --backend pulse-audio --id 'SINK_ID'`, or use `audio follow-default`. `audio retry` reopens the requested route without clearing Pause. If your audio server restarts, Klicky retries its connection automatically; check status before resuming. A renamed sink needs to be selected again. Output selection does not change a card's profile or port; configure those through your desktop audio settings.

On ALSA-only systems, only default-output playback is supported. This fallback is used only while following the system default, when the local desktop server is absent and Klicky has not yet connected to it successfully. An explicit `PULSE_SERVER` disables this fallback. It is never a substitute for a missing remembered device. If the desktop server starts later, `audio retry` can adopt it. Source builds need the `libpulse` development package as well as ALSA headers; the client library does not require running a separate PulseAudio daemon on PipeWire desktops.

</details>

<details>
<summary><strong>The wrong version runs, or “service” is unknown</strong></summary>

Check `command -v klicky`. A source-installed `~/.local/bin/klicky` can override `/usr/bin/klicky`. Remove the old source installation without `--purge` before switching to a package. Upgrade an older package if `service` is unavailable. [Migration steps](INSTALLATION.md#linux)

A running process is not the same as a responsive daemon. The current status command separately checks process existence and a matching IPC reply. If it reports responsive but you hear nothing, check input permissions and the audio route.

</details>

## Any system

<details>
<summary><strong>Bluetooth feels delayed</strong></summary>

Bluetooth can add transport delay. Compare laptop speakers or wired output. Smaller internal buffers cannot remove delay added by the output device.

</details>

<details>
<summary><strong>A live pack or volume change did not apply</strong></summary>

Check `klicky status` after the change. Use the app controls instead of editing config while it runs. Successful live pack/volume commands confirm the change was loaded, saved and applied. If a response fails or times out, inspect status and logs before retrying. A custom pack with the same name overrides the bundled pack. [Pack format](SOUND_PACKS.md)

</details>

Still stuck? [Open an issue](https://github.com/Muneer320/klicky/issues/new) with your OS, build/version, output device and reproduction steps. Keep passwords, recordings and unrelated logs private.
