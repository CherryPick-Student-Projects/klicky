# Klicky on Windows

Use Klicky on a **Windows 11 x64 desktop**. Its tray menu changes sounds and volume, pauses playback and controls login startup. Choose Microsoft Store or the standalone installer/portable ZIP; standalone downloads are unsigned.

## Install and start

**[Get Klicky from Microsoft Store](https://apps.microsoft.com/detail/9NLVFX7T2X6Q)**
for installation and Store-managed updates. Open Klicky from Start and use its
tray menu. Login startup is optional. [Store setup and removal](https://github.com/Muneer320/klicky/blob/master/docs/INSTALLATION.md#microsoft-store).

WinGet is also available:

```powershell
winget install --id Muneer320.Klicky --exact --source winget
```

Open Klicky from Start after setup and choose **Resume** from its tray menu. [WinGet updates and removal](https://github.com/Muneer320/klicky/blob/master/docs/INSTALLATION.md#winget). Choose one installation method. For the standalone setup helper, run in PowerShell:

```powershell
irm https://klicky.muneer320.tech/install.ps1 | iex
```

Or download the [published Windows installer](https://github.com/Muneer320/klicky/releases/download/v0.9.0/klicky-0.9.0-windows-x64-setup.exe). The helper verifies the download, opens the wizard and starts Klicky when it finishes.

The wizard installs the app and all ten packs for your user. It needs no elevation, Rust or Visual Studio. Open Klicky from Start, then choose **Resume** from the tray. Login startup is optional. [Other installation methods](https://github.com/Muneer320/klicky/blob/master/docs/INSTALLATION.md#windows)

<details>
<summary><strong>Portable use</strong></summary>

Extract the complete portable ZIP into a stable folder and open `klicky-desktop.exe`. Keep both executables, `sounds` and notices together. Use `--paused` to start without sounds. Remove login startup before moving or deleting a portable bundle.

</details>

## Everyday controls

Right-click the Klicky icon in the Windows notification area. If you don't see it, open the hidden icons menu. These Windows 11 screenshots show two ways Klicky v0.9.0 can be silent.

| Manually paused | Muted at 0% |
| --- | --- |
| ![Klicky tray showing Paused with Resume available and Pause disabled](https://raw.githubusercontent.com/Muneer320/klicky/master/docs/media/windows-tray-paused.png) | ![Klicky tray showing Ready with 0% checked in the Volume submenu](https://raw.githubusercontent.com/Muneer320/klicky/master/docs/media/windows-tray-muted.png) |
| Choose **Resume** to clear manual Pause. | Open **Volume** and choose a level above **0%**. |

**Pause** is temporary. The tray offers volume levels in 10% steps and remembers your choice across restarts. If you pause at 0%, choose **Resume** and raise the volume.

On builds with [quiet controls](https://github.com/Muneer320/klicky/blob/master/docs/CLI.md#quiet-controls), **Paused** can also mean Snooze is active. **Resume** only clears manual Pause. Wait for Snooze to expire or cancel it with the quiet controls.

Use **Refresh sound packs** to find newly added packs, then choose **Sound pack** to switch. Under **Audio output**, choose **Follow system default** to use the [Windows playback device](#choose-where-klicky-plays). Choose **Retry audio** to reopen the output or **Quit Klicky** to close the app.

Update checks run only when selected and show the installed/latest version; a separate action opens the supported update route. **Start with Windows** manages the Store startup task or the standalone bundle's login shortcut. Windows may independently disable or defer startup; [startup help](https://github.com/Muneer320/klicky/blob/master/docs/TROUBLESHOOTING.md).

The Store and Scoop expose the `klicky` command. Standalone v0.8.0 installers add `%LOCALAPPDATA%\Programs\Klicky` to your user PATH. Setup skips an existing entry and uninstall removes only the entry Setup added. Machine PATH is unaffected. For the older v0.7.0 installer, use `%LOCALAPPDATA%\Programs\Klicky\klicky.exe` directly.

After standalone Setup exits, close all terminal windows and launch PowerShell from Start. Windows can give a new process the PATH of its launcher, so a new tab or window opened by an older terminal or Explorer process can still use the old PATH. If PowerShell cannot find `klicky`, sign out of Windows and sign back in, then open PowerShell from Start again. You can use the full path in the meantime. [How Windows processes get their environment](https://learn.microsoft.com/en-us/windows/win32/procthread/environment-variables)

Run these commands from a portable folder, or use `klicky` when it is on PATH:

```powershell
.\klicky.exe status
.\klicky.exe list
.\klicky.exe switch eg-oreo
.\klicky.exe volume 0.5
.\klicky.exe pause
.\klicky.exe resume
.\klicky.exe retry-audio
.\klicky.exe stop
```

Pack and volume changes apply after loading and saving succeed. If the app is not running, they save for next start. Stop waits for confirmed process exit.

<details>
<summary><strong>Background launch and startup from the CLI</strong></summary>

```powershell
.\klicky.exe service enable
.\klicky.exe service disable
.\klicky.exe service start
.\klicky.exe service start --paused
.\klicky.exe service stop
.\klicky.exe service status
```

Enable registers the Store startup task or sibling desktop shortcut and starts the app; disable turns off that startup choice and stops this bundle. Start/stop changes this session without altering startup. `start --paused` affects a newly launched instance, not an already-running one. Existing Windows approval and edited/foreign startup entries are preserved. Startup work runs separately from playback; Quit waits for in-flight work.

</details>

Avoid editing your user PATH while installing or removing Klicky. If setup detects a concurrent change to the user PATH, it warns and leaves PATH unchanged. Windows does not guarantee an atomic update, so an edit between the final check and write can still be overwritten.

### Optional Pause and Resume keyboard shortcuts

With Klicky running, Windows shortcuts can send the same `pause` and `resume`
commands as the [CLI](CLI.md). A console window may briefly appear when you
trigger either shortcut. First find the full path to `klicky.exe`:

| Installation | Where to find the executable |
| --- | --- |
| Standalone installer | Open `%LOCALAPPDATA%\Programs\Klicky` in File Explorer. |
| Portable ZIP | Use `klicky.exe` from the folder where you extracted the ZIP. |
| Scoop | Run `(Get-Command klicky.exe -CommandType Application -All).Source` in PowerShell. Use the Scoop shim path if multiple installs are listed. |
| Microsoft Store | Run the same command and use the enabled alias under `%LOCALAPPDATA%\Microsoft\WindowsApps`. If it is missing, look for Klicky under **Settings → Apps → Advanced app settings → App execution aliases**. |

1. On your desktop, right-click and choose **New → Shortcut**. In the location
   field, enter the full executable path in quotes, followed by a space and
   `pause`. For example:

   ```text
   "C:\Program Files\My Portable Apps\Klicky\klicky.exe" pause
   ```

2. Name it **Pause Klicky**. Make another shortcut with the same path and
   `resume` instead of `pause`, then name it **Resume Klicky**.
3. In each shortcut's **Properties → Shortcut** tab, select **Shortcut key**
   and choose a different unused combination. Windows may add modifiers such
   as Ctrl+Alt. Check the displayed combination against your Windows and app
   shortcuts before saving. Keep the shortcuts on your desktop, and verify
   each action by checking the tray state while Klicky is running.
4. To remove a binding, clear **Shortcut key** in Properties or delete its
   shortcut file. This leaves Klicky and its settings in place.

## Choose where Klicky plays

The output picker is available from v0.8.0.

Open **Audio output** in the tray and choose your speakers or headphones. Klicky remembers the choice across restarts, even when Windows changes its default. For example, leave Windows/media on Bluetooth headphones and select laptop speakers for Klicky. Choose **Follow system default** to return to normal routing.

The menu marks the requested choice and shows the confirmed output. **Refresh outputs** updates the list; it may take a moment to return, so reopen the menu after checking. Duplicate names receive display numbers; Klicky remembers endpoint IDs, not those numbers. A speaker suggestion appears only when driver metadata identifies one, and never changes your choice automatically.

If the selected device disconnects, Klicky waits silently and reconnects to the same device when it returns. Pause stays paused during recovery. Choose another device or Follow system default when you want to switch; the app will not unexpectedly send sound through another output. Windows and other apps keep their own routing.

```powershell
.\klicky.exe audio outputs
.\klicky.exe audio select --backend wasapi --id 'COPY AN ID FROM THE LIST'
.\klicky.exe audio status
.\klicky.exe audio follow-default
```

Selection saves the requested choice before the background audio worker opens it. `audio status` confirms the active endpoint separately. Some drivers expose speakers and a wired headphone jack as one endpoint; Klicky cannot split hardware that Windows does not expose separately. Bluetooth output itself can still add transport delay. See the [audio command contract](CLI.md#audio-output-controls).

## Files and custom sounds

Standalone installer, portable and Scoop copies use `%LOCALAPPDATA%\Klicky\config.toml` and `%LOCALAPPDATA%\Klicky\sounds` for custom packs. Custom packs override bundled packs with the same name.

For a new Store installation, Windows redirects newly created data into `%LOCALAPPDATA%\Packages\MuneerAlam.Klicky_zj8ab2whxa2g0\LocalCache\Local\Klicky`. Put custom packs in its `sounds` subfolder. Existing standalone data can remain at the shared path above; back up both locations when switching methods. Store updates and Repair retain package-private data; Reset and uninstall clear it. Quit Klicky before Repair, and back up custom packs before Reset or removal.

Bundled sounds resolve beside the executable, not from the current working directory. `KLICKY_SYSTEM_SOUNDS_DIR` can supply an absolute alternate root. Discovery accepts up to 512 directories per root and 512 distinct pack names.

Klicky initially follows the default multimedia output. You can choose a remembered output instead; Retry audio reopens the requested device. Playback pauses outside the verified active/unlocked desktop and discards obsolete input on session transitions. Input is passive Raw Input: it does not suppress keys or synthesize text. [Troubleshooting](https://github.com/Muneer320/klicky/blob/master/docs/TROUBLESHOOTING.md)

## Diagnostics

```powershell
& "$env:LOCALAPPDATA\Programs\Klicky\klicky.exe" diagnostics
```

For Store/Scoop, use `klicky diagnostics` instead. This reads aggregate counters without pausing or restarting the app, recording keys or accessing a microphone. Compare reports with the same process ID and creation time:

| Counter | Meaning |
|---|---|
| Input `sent` | Presses sent to the coordinator |
| Input `repeats` | Held-key repeats suppressed intentionally |
| Input `stale` / `overflow` | Input rejected for age or queue capacity |
| `engine_stale` / `obsolete_epoch` | Presses rejected after input delivery or invalidated by state changes |
| `voice_drops` | Playback rejected at the voice limit |
| `dispatched` | Sounds handed to the mixer |

Snapshots are approximate concurrent totals, not audible-latency measurements. `input: null` means the input backend is absent. Older previews need an update to support this command. Keep reports local unless you choose to share them.

## Installation and recovery

**Microsoft Store:** updates are managed by Store. Quit Klicky before using **Settings → Apps → Installed apps → Klicky → Advanced options → Repair**. Back up custom packs before Reset or uninstall, which clear package-private data. Use Windows Settings to remove the Store copy; the PowerShell uninstaller handles standalone installer copies.

**Standalone installer:**

The installer uses `%LOCALAPPDATA%\Programs\Klicky`, preserves configuration and custom sounds on removal, and updates only after verifying shutdown and exclusive bundle ownership. It restarts a previously running app with its pause choice preserved. Another signed-in session or an unconfirmed shutdown blocks replacement.

If the installed `klicky.exe` is missing, the current installer can repair the owned bundle without running that executable. Quit Klicky in all signed-in sessions first. Its updated uninstaller also supports removal with the CLI absent, removing only an unchanged Klicky-owned login shortcut. Older installers need this repair before removal. A modified executable or an active bundle is refused; resolve any Windows Security detection before retrying.

If an update fails, the installer attempts to restore previous files, Start entry and Installed Apps registration. It keeps unresolved recovery material in `%LOCALAPPDATA%\KlickyInstaller\recovery`. Preserve that folder until recovery finishes. `payload` holds the old bundle; the adjacent file/hash lists and external metadata describe its snapshot. Ask for help before running a partial bundle or deleting the recovery copy.

Remove the installed app through **Settings → Apps → Installed apps**. Edited or other-bundle startup entries are preserved. Do not manually replace a running bundle or move a portable copy into the managed install directory.

<details>
<summary><strong>Build from source</strong></summary>

Install Rust 1.87+ MSVC, Visual Studio C++ tools and the Windows SDK resource compiler. From the checkout:

```powershell
cargo build --locked --release
$env:KLICKY_SYSTEM_SOUNDS_DIR = (Resolve-Path .\sounds).Path
.\target\release\klicky-desktop.exe --paused
```

The console entry point `klicky.exe start` uses the same engine. `--seconds 30` bounds a session; `--benchmark` prints aggregate internal dispatch diagnostics at exit, without key names. The shared [brand assets](https://github.com/Muneer320/klicky/tree/master/assets/branding) are committed; Node is not needed to build or run the app.

</details>

<details>
<summary><strong>Build portable and installer packages</strong></summary>

Use PowerShell 7 with the source-build tools above, from a clean committed checkout:

```powershell
pwsh -NoProfile -File .\scripts\build-windows-portable.ps1
pwsh -NoProfile -File .\scripts\build-windows-installer.ps1 -CompilerPath 'C:\path\to\ISCC.exe'
```

The installer compiler is official Inno Setup 7.1.1 x64. Output is under `target/windows-dist`. `-PortableArchive` reuses an archive from the same source. Builders verify manifests, DLL imports, payload inventory and licenses; `BUILD-INFO.json` records source/toolchain/hash provenance. Archives contain notices and the required decoder source material.

For unattended installation, use `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART` and an explicit `/LOG="C:\path\to\install.log"`. Fresh silent installs do not launch the app. `/TASKS="startup"` opts in to login startup; custom `/DIR` locations are refused. Exit 10 means installation completed with a post-install warning about the user PATH update, startup registration or restarting. Inspect the log and tray to identify the warning and confirm the affected action.

[Release engineering checklist](https://github.com/Muneer320/klicky/blob/master/docs/PACKAGING.md#release-checklist) · [Measurement tooling](https://github.com/Muneer320/klicky/blob/master/tools/windows-qualification/USAGE.md) · [Microsoft Store packaging](https://github.com/Muneer320/klicky/blob/master/docs/WINDOWS_STORE.md)

</details>
