# Install, update or remove Klicky

[Back to README](../README.md) · [Visual field guide](https://klicky.muneer320.tech/guide.html#installation) · [Troubleshooting](TROUBLESHOOTING.md)

## Installation channels

[v0.9.0](https://github.com/Muneer320/klicky/releases/tag/v0.9.0) is the current stable GitHub release. An existing checkout builds the revision you checked out. Package channels can update separately; check their version before installing.

| Platform and channel | What is available |
| --- | --- |
| Windows 11 x64 · Microsoft Store | The [Store listing](https://apps.microsoft.com/detail/9NLVFX7T2X6Q) is live. Microsoft Store determines which version you receive. See [Store setup](#microsoft-store). |
| Windows 11 x64 · standalone | The [stable release](https://github.com/Muneer320/klicky/releases/tag/v0.9.0) publishes an unsigned installer and portable ZIP. See [standalone setup](#standalone-installer-and-portable-zip). |
| Windows 11 x64 · WinGet | The public WinGet catalog installs the stable EXE package. See [WinGet setup](#winget). |
| Windows 11 x64 · Scoop | The [project bucket](https://github.com/Muneer320/scoop-bucket) installs the stable portable ZIP. See [Scoop setup](#scoop). |
| macOS · Apple Silicon | The [project Homebrew tap](https://github.com/Muneer320/homebrew-tap) builds the stable release from source. The [macOS source installer](#macos) is also available. |
| macOS · Intel | Use the [macOS source installer](#macos), which builds from the stable source archive. |
| Ubuntu 24.04+ or compatible Debian · amd64 | The [signed APT repository](APT_REPOSITORY.md) publishes Debian packages from stable releases. |
| Arch or Omarchy · x86_64 | Install the [published Arch package](https://github.com/Muneer320/klicky/releases/download/v0.9.0/klicky-0.9.0-1-x86_64.pkg.tar.zst) with the [Linux instructions](#linux). |
| Other Linux setups | See [Linux source builds](#linux-from-source). The download helper builds the stable source archive. |

Publication is still pending for the [official Omarchy engine package (#143)](https://github.com/Muneer320/klicky/issues/143). [AUR publication](AUR_SUBMISSION.md) is deferred. Klicky Bar has its own [published marketplace listing](https://plugins.omarchy.org/plugin.html?id=io.github.muneer320.klicky-bar) and requires a separate engine install. Follow the [distribution rollout (#149)](https://github.com/Muneer320/klicky/issues/149) for status changes.

## Centralized update command

Available from v0.7.0. On v0.6.1 or earlier, use your original installer or package manager once to get the updater.

```sh
klicky update --check
klicky update
```

`--check` shows the installed version, latest stable GitHub release and recognized installation method. It does not open an installer, stop playback or change files. Checks happen only when requested. GitHub receives a normal HTTPS request; no typing, settings or usage statistics are sent.

`klicky update` explains the update route and asks for confirmation. `--yes` accepts that handoff for terminal automation; it does not accept installer terms, bypass security or confirm completion. The Windows tray's **Check for updates** action uses the same check and offers the same handoff.

- **Microsoft Store:** opens Store's Downloads and updates page. Store controls which version is available.
- **Windows standalone installer:** opens an update terminal and the official installer wizard. Existing settings and custom packs remain.
- **Scoop (per-user):** opens a terminal, stops a running copy, refreshes Scoop and updates Klicky. A running/paused copy is restarted in its previous playback state; a stopped copy stays stopped.
- **Homebrew:** updates the tap and formula. A previously running engine and menu helper are restarted; the engine's paused state is restored. Login-startup preferences are not enabled by the updater.
- **APT:** refreshes repository metadata and upgrades the installed `klicky` package. It may request `sudo` approval.
- **pacman:** offers a full `pacman -Syu` system upgrade for packages available in configured repositories. It does not download newer GitHub release packages. If you installed Klicky with `pacman -U`, download the newer release package and install it with `sudo pacman -U` again. Review pacman's transaction before accepting it.
- **Source, portable, global Scoop or unknown copies:** shows manual guidance instead of guessing an installation method or replacing files.

Package-manager versions can arrive later than the GitHub release. A successful check is not proof that your manager already offers that version, and a Windows terminal handoff is not confirmation that installation completed. Use `klicky --version` after installation. Standalone Windows v0.8.0 installers add Klicky to your user PATH. See [Windows terminal setup](WINDOWS.md#everyday-controls) if a new terminal still uses the old PATH. For the older v0.7.0 installer, use the full path `%LOCALAPPDATA%\Programs\Klicky\klicky.exe`.

For the optional Linux source-built tray controller, see [Linux tray controls](LINUX_TRAY.md). The v0.8.0 source archive includes it separately from the engine; normal engine packages do not install it automatically.

## Windows

**Windows 11 x64.** [Get Klicky from Microsoft Store](https://apps.microsoft.com/detail/9NLVFX7T2X6Q), then open it from Start. Use the tray menu to choose a pack, adjust volume, pause/resume or enable **Start with Windows**. The Store installs the complete app and manages updates.

### Microsoft Store

The Store package includes the CLI and all ten sound packs. No separate sound download, build tools or administrator terminal is needed. The `klicky` app execution alias is available in a new terminal; if it is missing, check **Settings → Apps → Advanced app settings → App execution aliases**.

Login startup starts disabled and can be enabled from the tray. If Windows has disabled it, use **Settings → Apps → Startup**. Windows may defer startup while signing in.

Store settings and custom sounds can live in the package's per-user data area. See [Windows files and custom sounds](WINDOWS.md#files-and-custom-sounds) for the path and the distinction from existing standalone settings. Back up custom packs before switching installation methods; use one copy for login startup.

Store updates retain app data. To remove it, quit Klicky and choose **Settings → Apps → Installed apps → Klicky → Uninstall**. Uninstall and **Advanced options → Reset** clear package-private data; **Repair** preserves it. Existing standalone files in `%LOCALAPPDATA%\Klicky` can remain. The PowerShell removal helper is for standalone installer copies, not the Store package.

### Standalone installer and portable ZIP

For the standalone installer, run in PowerShell:

```powershell
irm https://klicky.muneer320.tech/install.ps1 | iex
```

The helper verifies the published installer against its SHA-256 file, opens setup and starts the app without changing Windows security settings. It respects the wizard’s paused-launch choice. Prefer to inspect it first? [Download the script](https://klicky.muneer320.tech/install.ps1). For a file download instead, use the [Windows installer](https://github.com/Muneer320/klicky/releases/download/v0.9.0/klicky-0.9.0-windows-x64-setup.exe).

Follow the wizard and choose your login-startup preference. Open Klicky from Start if it is not already running, then choose **Resume** in the tray menu if paused. Rust, Visual Studio and separate sound downloads are not needed. The Windows installer and executables are unsigned.

<details>
<summary><strong>Portable ZIP</strong></summary>

Extract the entire Klicky ZIP into a folder you intend to keep. Open `klicky-desktop.exe`, then use its tray menu. Keep `sounds`, both executables and notices together. If login startup is enabled, leave the folder at the same location.

</details>

[Windows controls, paths and developer builds](WINDOWS.md)

### WinGet

Run in PowerShell with WinGet installed (included with Windows App Installer):

```powershell
winget install --id Muneer320.Klicky --exact --source winget
```

Complete any installer prompts, then open Klicky from Start and choose **Resume** from its tray menu. Choose login startup in setup or the tray menu. This installs the standalone EXE edition with all ten packs; it is unsigned and Windows may show an unknown-publisher warning. Use one installation method and avoid running separate Store, Scoop or portable copies alongside it.

To update or uninstall that edition:

```powershell
winget upgrade --id Muneer320.Klicky --exact --source winget
winget uninstall --id Muneer320.Klicky --exact --source winget
```

Run only the command you need. Normal removal keeps settings and custom sounds. For complete data removal, use the [standalone purge instructions](#uninstall). The tray updater still uses the standalone installer route; WinGet is another way to manage the same EXE edition.

### Scoop

With [Scoop](https://scoop.sh/) installed, run in your normal PowerShell window:

```powershell
scoop bucket add klicky https://github.com/Muneer320/scoop-bucket
scoop install klicky/klicky
klicky service start
```

This installs the complete portable app, adds a Start shortcut and exposes `klicky` on PATH. Enable login startup with `klicky service enable`; installation alone does not start monitoring. Use one installation method: uninstall an existing installer copy first, preserving settings.

For updates, run `klicky service stop`, `scoop update`, `scoop update klicky`, then `klicky service start`. Scoop checks running apps before update hooks, so stopping first is required. [Bucket and lifecycle details](https://github.com/Muneer320/scoop-bucket)

## macOS

Run in Terminal:

```bash
curl -fsSL https://klicky.muneer320.tech/install.sh | bash
```

Setup downloads the source, prepares missing Rust and Apple build tools, installs Klicky and its menu bar control, and starts them. It enables login startup too. Approve Apple's build-tools dialog if shown; the installer waits for it to finish. First setup can take several minutes. Apple may request administrator approval for its tools; Klicky itself is installed for your user.

If ordinary keys are silent, check **System Settings → Privacy & Security → Input Monitoring** for `~/.local/bin/klicky`. A responsive service can open the audio stream while macOS blocks keyboard events. If macOS prompts for **Accessibility** (called **Device Control and Data Access** on some versions), use the same installed file. If startup fails, the installer shows the file in Finder and retries for up to ten minutes. See [macOS troubleshooting](TROUBLESHOOTING.md#macos) for permission and restart steps.

Use the menu to control playback, volume, sound packs, audio output and login
startup. Volume zero mutes without pausing; quitting the menu helper leaves the
engine running. **Check for updates** checks stable releases without installing
or changing playback. **Refresh Status** retries a failed status check.

Since v0.8.0, **Audio Output** can follow the system default or remember a
Core Audio device. A disconnected remembered device stays selected and silent
until it returns or you choose another. Hover over duplicate names to see their
IDs. Install the CLI and helper from the same revision; unsupported audio
controls are disabled without disabling otherwise available playback controls.
See [macOS menu checks](../CONTRIBUTING.md#macos-menu-checks) for development.

#### Native menu bar walkthrough

Captured with Klicky `v0.9.0` on macOS `27.2.1` (Build `26B131`, Apple M5, `arm64`, source installer via `install.sh`).

- **Main menu:** Playback, service and login-startup controls.

  ![Klicky macOS menu bar dropdown showing Klicky is Running, Refresh Status, Check for updates, enabled Pause, disabled Resume, Volume, Sound Pack, Audio Output submenus, Stop Klicky, Start Klicky at Login, and Quit Menu Bar App](media/macos-menu-overview.jpg)
  *Main Klicky menu bar dropdown while running on macOS 27.2.1 (Pause enabled, Resume and Start Klicky disabled, Start Klicky at Login unchecked matching `autostart: disabled`).*

- **Sound Pack submenu:** Refresh the list after adding or removing [custom packs](SOUND_PACKS.md); this does not reload the active pack’s audio.

  ![Klicky macOS Sound Pack submenu listing ten bundled sound packs with a checkmark beside eg-oreo and Refresh Sound Packs at the bottom](media/macos-menu-sound-packs.jpg)
  *Sound Pack submenu showing the active pack (`eg-oreo`) and Refresh Sound Packs.*

- **Audio Output submenu:** Select a device, refresh the list or retry audio without clearing Pause.

  ![Klicky macOS Audio Output submenu showing Output MacBook Air Speakers, checked Follow System Default, MacBook Air Speakers System Default, Retry Audio, and Refresh Audio Outputs](media/macos-menu-audio-output.jpg)
  *Audio Output submenu following the system default (`MacBook Air Speakers`).*

To skip the menu bar helper:

```bash
curl -fsSL https://klicky.muneer320.tech/install.sh | bash -s -- --no-menu
```

<details>
<summary><strong>Build from an existing checkout, or skip the menu bar helper</strong></summary>

```bash
git clone https://github.com/Muneer320/klicky.git
cd klicky
./scripts/install-macos.sh
./scripts/install-macos-menu-bar.sh
```

The second script is optional. Existing-checkout builds need Rust 1.87+ and the Xcode Command Line Tools; the download installer prepares missing tools for you.

The installed binary is `~/.local/bin/klicky`; sound packs are in `~/Library/Application Support/klicky/sounds`. Use Input Monitoring for that installed binary when ordinary keys are silent; if macOS requests Accessibility or Device Control and Data Access, use the same file rather than the development copy under `target/release`.

</details>

### Homebrew

On **Apple Silicon**, with [Homebrew](https://brew.sh/) and Apple's Command Line Tools installed:

```bash
brew install muneer320/tap/klicky && brew services start muneer320/tap/klicky && klicky service enable
```

The project tap builds from source and includes all packs. **Intel Macs use the one-line installer above**: Klicky still supports Intel, while Homebrew has [ended supported Intel coverage and new Intel bottles](https://docs.brew.sh/Support-Tiers#future-macos-support). Homebrew manages the menu helper; Klicky's `service` commands manage the sound daemon. Omit `brew services start muneer320/tap/klicky` to skip the menu.

If ordinary keys are silent, allow the **actual executable shown by `brew info klicky`** in Input Monitoring. If macOS requests Accessibility or Device Control and Data Access, use that same file, then run `klicky service start`. This differs from the source-install path. Remove a previous source installation without purge before switching; do not run both menu helpers.

Update:

```bash
klicky service stop && brew update && brew upgrade muneer320/tap/klicky && brew services restart muneer320/tap/klicky && klicky service start
```

If you opted out of the menu, omit `brew services restart muneer320/tap/klicky` from that line. Settings survive updates; macOS may request keyboard-access approval again after a rebuild. [Tap and maintenance details](https://github.com/Muneer320/homebrew-tap)

## Linux

On Ubuntu 24.04+ / compatible Debian **amd64**, or Arch / Omarchy **x86_64**:

```bash
curl -fsSL https://klicky.muneer320.tech/install.sh | bash
```

Use a terminal with `curl`. APT setup installs GnuPG if needed. The installer verifies Klicky's repository key, uses a dedicated `Signed-By` source and installs the package. Arch uses the published package and verifies its release checksum. Both enable and start the systemd user service and include all ten packs. Compatible Omarchy shells also get the bar toggle. Run the command as your desktop user, without prefixing it with `sudo`.

To skip the Omarchy toggle:

```bash
curl -fsSL https://klicky.muneer320.tech/install.sh | bash -s -- --no-omarchy-toggle
```

The toggle needs Omarchy's QML shell and its `shell.json`. Older or different shell setups need their own integration; the installer reports missing requirements without replacing an unrelated bar configuration.

<details>
<summary><strong>Install a package manually</strong></summary>

Copy the command for your distribution. These download the package directly, without opening a release page:

```bash
# Ubuntu / Debian
curl -fL --retry 2 -o klicky.deb \
  https://klicky.muneer320.tech/pool/main/k/klicky/klicky_0.9.0-1_amd64.deb
sudo apt install ./klicky.deb

# Arch / Omarchy
curl -fL --retry 2 -o klicky.pkg.tar.zst \
  https://github.com/Muneer320/klicky/releases/download/v0.9.0/klicky-0.9.0-1-x86_64.pkg.tar.zst
sudo pacman -U ./klicky.pkg.tar.zst
```

The one-command installer above handles repository-key or checksum verification for you. These manual downloads use HTTPS; signed APT is recommended for ongoing Debian/Ubuntu updates.

Use only the command for your distribution. Then start Klicky now and at login:

```bash
systemctl --user enable --now klicky.service
```

The Debian package requires glibc 2.39+, `libasound2t64`, `libpulse0`, systemd and udev. For repository updates, see [APT setup](APT_REPOSITORY.md).

</details>

<details>
<summary><strong>Moving from a source installation to a package</strong></summary>

A user-local binary or service can override the packaged one. From the old checkout, run:

```bash
./scripts/uninstall-linux.sh
```

Leave off `--purge` to keep settings and custom packs, then install the package. Check `command -v klicky` if your shell still finds the old copy.

</details>

### Linux from source

Use this on Fedora, older distributions, other architectures, or when developing Klicky. Install Rust 1.87+, Git and your distribution's ALSA and PulseAudio client development packages:

```bash
# Ubuntu / Debian
sudo apt install git pkg-config libasound2-dev libpulse-dev

# Arch / Omarchy
sudo pacman -S --needed git alsa-lib libpulse pkgconf

# Fedora
sudo dnf install git alsa-lib-devel pulseaudio-libs-devel pkgconf-pkg-config
```

Use only your distribution's command. Then:

```bash
git clone https://github.com/Muneer320/klicky.git
cd klicky
./scripts/install-linux.sh
```

The script builds and installs the binary, packs, keyboard-only udev rule and systemd user service. For an automatic source build, use `curl -fsSL https://klicky.muneer320.tech/install.sh | bash -s -- --source`. It prepares missing Rust and supported distribution build dependencies, then starts the service. The [Omarchy toggle](OMARCHY.md) is included on compatible Omarchy setups unless skipped.

<details>
<summary><strong>Manual Linux setup or a system without systemd</strong></summary>

From a checkout:

```bash
cargo build --release
install -Dm755 target/release/klicky "$HOME/.local/bin/klicky"
mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}/klicky/sounds"
cp -a sounds/. "${XDG_CONFIG_HOME:-$HOME/.config}/klicky/sounds/"
sudo install -Dm644 packaging/udev/70-klicky.rules /etc/udev/rules.d/70-klicky.rules
sudo udevadm control --reload-rules
sudo udevadm trigger --subsystem-match=input
```

With systemd, also install and enable the user unit:

```bash
install -Dm644 packaging/systemd/klicky.service "${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/klicky.service"
systemctl --user daemon-reload
systemctl --user enable --now klicky.service
```

Without systemd/udev, provide keyboard-device access and use your session's startup mechanism to run `~/.local/bin/klicky start`. `KLICKY_SKIP_UDEV=1` skips rule installation in the source installer when access is already managed elsewhere. `KLICKY_SYSTEM_SOUNDS_DIR` supplies an additional pack root.

</details>

## Uninstall

Choose the method you installed with. The download-helper commands stop Klicky, disable its login startup and remove the engine and its bundled desktop controls. If you installed the optional source-built Linux tray, [remove it separately](LINUX_TRAY.md#login-startup-upgrade-and-removal). **These helpers keep settings and custom packs by default.**

Installed through Microsoft Store? Follow [Store removal](#microsoft-store); it clears package-private data. For Homebrew or Scoop, use [package-manager removal](#package-manager-removal).

<details>
<summary><strong>Linux or macOS</strong></summary>

```bash
curl -fsSL https://klicky.muneer320.tech/uninstall.sh | bash
```

To also delete Klicky's settings and custom sounds:

```bash
curl -fsSL https://klicky.muneer320.tech/uninstall.sh | bash -s -- --purge
```

Linux removal handles the APT/Arch package or source binary, user service, Klicky's device rule and APT source/key. On Omarchy it removes only the Klicky bar entry/module, keeping the rest of your bar configuration. Other signed-in users must stop their packaged copies before package removal.

macOS removal unloads the daemon and menu helper, removes their LaunchAgents and binaries, and removes the installed menu images. Apple Accessibility permission can be removed in System Settings afterward. General-purpose Rust and Apple build tools stay installed.

</details>

<details>
<summary><strong>Windows installer setup</strong></summary>

```powershell
irm https://klicky.muneer320.tech/uninstall.ps1 | iex
```

This opens the registered Klicky uninstaller, which stops the app and removes its installed tray app, Start shortcut, owned login shortcut and, from v0.8.0, the user PATH entry the installer added. A PATH entry you added yourself is left alone. Complete the wizard; no second command is needed.

To also remove settings, custom sounds and Klicky installer data:

```powershell
& ([scriptblock]::Create((irm https://klicky.muneer320.tech/uninstall.ps1))) -Purge
```

Use `-WhatIf` in place of `-Purge` to preview without changing anything. If removal is cancelled or fails, personal data is kept. Close remaining portable copies before purging; linked/junction data folders are reported for inspection rather than followed.

Windows **Settings → Apps → Installed apps → Klicky → Uninstall** remains available as well.

</details>

<details>
<summary><strong>Windows portable copy</strong></summary>

In the portable app's tray menu, turn off its login startup and choose Quit, then delete the extracted bundle. Keep unrelated files in the parent folder. The installer-removal helper does not search your drives or delete development/portable folders it cannot identify safely. After closing all copies, its `-Purge` command above can remove the shared Klicky settings too.

</details>

### Package-manager removal

**Homebrew:** run the full line before removing the formula, so both daemon and menu are stopped and unregistered:

```bash
klicky service disable && brew services stop muneer320/tap/klicky && brew uninstall muneer320/tap/klicky
```

Plain `brew uninstall` cannot clean Klicky's independently managed daemon registration. Settings/custom packs remain in `~/Library/Application Support/klicky`.

**Scoop:** removal stops the owned bundle and removes its owned login shortcut:

```powershell
scoop uninstall klicky
```

Settings/custom packs remain in `%LOCALAPPDATA%\Klicky`. Scoop's `--purge` removes its integration state only, not that shared folder. After removing every Klicky installation, delete the settings folder yourself if you also want to erase preferences and custom packs.

## Updates and removal

Choose the method you used to install. The methods below keep settings and custom sounds unless you explicitly purge them. Microsoft Store package removal clears package-private data; see the [Store data lifecycle](WINDOWS_STORE.md#runtime-integration) for the difference between new Store settings and files retained from an EXE installation.

<details>
<summary><strong>Windows</strong></summary>

**Microsoft Store:** use Store-managed updates. Quit Klicky if an update is waiting for it to close. [Store removal and data lifecycle](#microsoft-store).

**Standalone installer:** run a newer installer to update. It stops the installed app, updates the files and restores its previous running/pause choice. Remove it through **Settings → Apps → Installed apps → Klicky**.

For a portable copy, remove its login startup from the tray, choose Quit and delete the bundle. Do not replace files while it is running. See [Windows recovery](WINDOWS.md#installation-and-recovery) if an update fails.

</details>

<details>
<summary><strong>Linux packages</strong></summary>

Stop Klicky before updating its package, then start it afterward:

```bash
systemctl --user stop klicky.service
# Update through APT, or install the newer downloaded package.
sudo apt update && sudo apt install --only-upgrade klicky  # APT repository
systemctl --user start klicky.service
```

For a downloaded Arch or Debian package, replace the APT command with the corresponding package-install command above. Other signed-in users must stop their packaged Klicky processes too. Arch builds with Klicky's transaction hook abort upgrade/removal while a packaged engine is running; this protection takes effect after the hook has been installed, so stop Klicky manually before the first upgrade from an older package. If an update fails, resolve the reported error and restart the service when ready.

To remove:

```bash
systemctl --user disable --now klicky.service
# Ubuntu / Debian
sudo apt remove klicky
# Arch / Omarchy
sudo pacman -R klicky
```

Use only your package manager. [Remove the APT source](APT_REPOSITORY.md) if it is no longer wanted. The optional Omarchy toggle has [separate removal steps](OMARCHY.md).

</details>

<details>
<summary><strong>Linux source install</strong></summary>

Update your checkout and rerun `./scripts/install-linux.sh`. Remove with `./scripts/uninstall-linux.sh`. Add `--purge` only when you also want to delete its user configuration and sounds.

</details>

<details>
<summary><strong>macOS source install</strong></summary>

Rerun the download installer, or update the checkout and rerun both macOS installers. If input stops after replacing the binary, check Accessibility permission for the installed copy.

To remove the app and optional helper while keeping settings and sounds:

```bash
~/.local/bin/klicky service disable
launchctl bootout "gui/$(id -u)/dev.klicky.menu" 2>/dev/null || true
rm -f "$HOME/Library/LaunchAgents/dev.klicky.menu.plist" \
      "$HOME/.local/bin/klicky-menu" \
      "$HOME/.local/bin/klicky"
```

You may remove its Accessibility entry afterward. Settings remain in `~/Library/Application Support/klicky`.

</details>
