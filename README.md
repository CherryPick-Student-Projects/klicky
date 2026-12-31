# Klicky

**Mechanical keyboard sounds for Linux, macOS and Windows 11.** Give the keyboard you already own a sound you enjoy, whether you're writing code, taking notes or chatting with friends.

<p align="center"><a href="https://klicky.muneer320.tech/#demo"><img src="assets/branding/social-preview.jpg" width="1280" height="640" alt="Watch Klicky's sound demo: Klicky leaning on a purple keycap beside the wordmark and tagline."></a></p>

<p align="center"><strong>A little sound for every keystroke.</strong><br><a href="https://klicky.muneer320.tech/#demo">Watch the 45-second demo</a> · <a href="https://klicky.muneer320.tech/#sounds">Listen to the packs</a> · <a href="#install">Install</a> · <a href="#everyday-use">Everyday use</a> · <a href="#help-and-faq">Help</a> · <a href="https://klicky.muneer320.tech/guide.html">Full guide</a></p>

<p align="center"><a href="https://github.com/Muneer320/klicky/actions/workflows/ci.yml"><img src="https://github.com/Muneer320/klicky/actions/workflows/ci.yml/badge.svg" alt="CI status"></a> <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-7435b4" alt="MIT license"></a> <a href="docs/SOUND_PACKS.md"><img src="https://img.shields.io/badge/sound_packs-10-c084fc" alt="10 included sound packs"></a> <a href="https://www.bestpractices.dev/projects/16774"><img src="https://www.bestpractices.dev/projects/16774/badge" alt="OpenSSF Best Practices status"></a></p>

There's someone under your keys. **Klicky**, our curious little mascot, loves a good typing rhythm and settles down when you do. [Meet Klicky.](docs/CHARACTER.md)

The app runs quietly in the background. Pick a pack, set the volume and carry on typing.

[Ask a question or share your setup](https://github.com/Muneer320/klicky/discussions) · [Browse the wiki](https://github.com/Muneer320/klicky/wiki) · [Support development](https://github.com/sponsors/Muneer320)

- **Find your sound.** Ten included packs: Cherry MX Black, Blue, Brown and Red in PBT/ABS variants, plus EG Oreo and EG Crystal Purple. You can add your own recordings too.
- **Control it from your desktop.** Windows tray, macOS menu bar, Klicky Bar on Omarchy, or the optional Linux tray and Waybar/i3blocks/Polybar adapters.
- **Choose where Klicky plays.** Follow the system default or remember a separate output, with recovery that keeps Pause set. [Audio output guide](docs/CLI.md#audio-output-controls).
- **Keep it local.** No account or subscription. Normal playback stores no typed text and makes no network requests.
- **Built in Rust for responsive playback.** Sounds are decoded when a pack loads and reused while you type.

## Install

**Prefer a package manager?** Klicky is available through these routes:

| Your system | Install with | Setup |
|---|---|---|
| Ubuntu / compatible Debian | **APT** | [Add Klicky's signed repository](docs/APT_REPOSITORY.md) |
| Windows 11 · x64 | **Microsoft Store** | [Get Klicky](https://apps.microsoft.com/detail/9NLVFX7T2X6Q) |
| macOS · Apple Silicon | **Homebrew** | [Install from Klicky's tap](docs/INSTALLATION.md#homebrew) |
| Windows 11 · x64 | **WinGet** | `winget install --id Muneer320.Klicky --exact --source winget` |
| Windows 11 · x64 | **Scoop** | [Install from Klicky's bucket](docs/INSTALLATION.md#scoop) |
| Arch / Omarchy · x86_64 | **pacman** | [Download and install the release package](docs/INSTALLATION.md#linux) |

The Arch route uses `pacman -U` with a downloaded package, not an AUR or `pacman -S` listing. Each setup guide includes the required repository or bucket and startup steps.

**Open your system below and copy the command.** The setup helpers install the app and sounds, then start Klicky. Follow any setup or permission prompts. For downloads and more methods, use the [installation picker](https://klicky.muneer320.tech/#install).

<details>
<summary><strong>Linux · Ubuntu / compatible Debian, Arch / Omarchy</strong></summary>

Run in a terminal as your normal desktop user:

```bash
curl -fsSL https://klicky.muneer320.tech/install.sh | bash
```

Uses signed APT packages on **Ubuntu 24.04+ / compatible Debian amd64**, or the release package on **Arch / Omarchy x86_64**. Setup asks for sudo when needed and enables login startup. Have `curl` installed first.

Compatible Omarchy setups include the bar toggle. To skip it, use `bash -s -- --no-omarchy-toggle` at the end of the command. For Fedora, older distributions or other architectures, build from source:

```bash
curl -fsSL https://klicky.muneer320.tech/install.sh | bash -s -- --source
```

[All Linux methods and prerequisites](docs/INSTALLATION.md#linux) · [Signed APT setup](docs/APT_REPOSITORY.md) · [Omarchy integration](docs/OMARCHY.md) · [Klicky Bar marketplace listing](https://plugins.omarchy.org/plugin.html?id=io.github.muneer320.klicky-bar)

</details>

<details>
<summary><strong>macOS · Apple Silicon and Intel</strong></summary>

Run in Terminal:

```bash
curl -fsSL https://klicky.muneer320.tech/install.sh | bash
```

Builds Klicky from source, prepares missing Rust and Apple build tools, includes the menu bar control and enables login startup. First setup can take several minutes; approve Apple's tools dialog if shown.

If ordinary keys are silent, allow **`~/.local/bin/klicky`** in **System Settings → Privacy & Security → Input Monitoring**. If macOS asks for Accessibility or Device Control and Data Access, use the same installed file. Setup shows the file and retries startup while you approve access. To skip the menu helper, use `bash -s -- --no-menu` at the end of the command.

**Already use Homebrew on Apple Silicon?** With Homebrew and Apple's build tools installed:

```bash
brew install muneer320/tap/klicky && brew services start muneer320/tap/klicky && klicky service enable
```

This also builds from source. Use Input Monitoring for the executable shown by `brew info klicky` when ordinary keys are silent; follow any additional macOS permission prompt for that same file, then run `klicky service start`. Use one installation method; Intel Macs use the installer above.

[macOS setup](docs/INSTALLATION.md#macos) · [Homebrew setup, updates and removal](docs/INSTALLATION.md#homebrew)

</details>

<details>
<summary><strong>Windows 11 · x64</strong></summary>

<a href="https://apps.microsoft.com/detail/9NLVFX7T2X6Q"><img src="assets/website/microsoft-store.svg" alt="Download Klicky from the Microsoft Store" width="200" /></a>

Install Klicky from the Store for automatic updates. Open it from Start, then use its tray menu for sounds and optional login startup. All ten packs are included.

<details>
<summary>Other methods: WinGet, PowerShell installer, portable ZIP or Scoop</summary>

With WinGet, run in PowerShell, then open Klicky from Start and choose **Resume** from its tray menu:

```powershell
winget install --id Muneer320.Klicky --exact --source winget
```

[WinGet updates and removal](docs/INSTALLATION.md#winget). Use one installation method. For the standalone setup helper, run:

```powershell
irm https://klicky.muneer320.tech/install.ps1 | iex
```

Downloads the installer, verifies its SHA-256 and opens setup for your user. Choose whether to start at login; the helper starts Klicky after setup. No Rust, Visual Studio or administrator terminal needed.

Prefer to click a download? Get the [Windows installer](https://github.com/Muneer320/klicky/releases/download/v0.9.0/klicky-0.9.0-windows-x64-setup.exe) or [portable ZIP](https://github.com/Muneer320/klicky/releases/download/v0.9.0/klicky-0.9.0-windows-x64.zip). For the ZIP, extract the whole folder and open `klicky-desktop.exe`.

Already use Scoop? Follow the [Scoop setup guide](docs/INSTALLATION.md#scoop).

</details>

[Windows controls and troubleshooting](docs/WINDOWS.md) · [All Windows installation methods](docs/INSTALLATION.md#windows)

</details>

> [!NOTE]
> The standalone Windows EXE/ZIP downloads are unsigned; the Microsoft Store package is signed through Store delivery. If Windows Security reports a threat, stop setup and follow the [security-block guidance](docs/TROUBLESHOOTING.md#windows).

Want to read the helpers first? [Linux/macOS script](https://klicky.muneer320.tech/install.sh) · [Windows script](https://klicky.muneer320.tech/install.ps1)

## Everyday use

Once setup finishes, type in any ordinary app to hear Klicky. Here's where to find the controls:

| System | Where to look |
|---|---|
| **Windows** | Tray menu: choose a pack, change volume, Pause/Resume, retry audio or choose login startup. |
| **macOS** | Menu bar: choose a pack, change volume, Pause/Resume or choose login startup. Terminal controls are available too. |
| **Linux** | Terminal controls below. [Klicky Bar](docs/OMARCHY.md) adds pack, volume, Pause/Resume and startup controls on Omarchy 4.5+. |

On Linux and macOS, try:

```bash
klicky list                       # List sound packs
klicky switch cherrymx-blue-pbt    # Choose a pack
klicky volume 0.5                 # Set volume to 50% (range: 0 to 1)
klicky status                     # Check current state
```

Source installations use `~/.local/bin/klicky` if your shell doesn't find `klicky`. Microsoft Store and Scoop expose `klicky` in a new Windows terminal. For the standalone Windows installer, use:

```powershell
& "$env:LOCALAPPDATA\Programs\Klicky\klicky.exe" status
```

<details>
<summary><strong>Start, stop and choose login startup</strong></summary>

```bash
klicky service start     # Start this session
klicky service stop      # Stop now; keep login startup
klicky service enable    # Start now and at login
klicky service disable   # Stop now and disable login startup
```

These commands also work through the Windows CLI. The Windows tray has **Start with Windows**; Windows may independently disable or delay startup. Homebrew manages the menu helper separately; see its [service instructions](docs/INSTALLATION.md#homebrew).

[Full CLI reference](docs/CLI.md)

</details>

Want to customize further? Use the [configuration guide](docs/CONFIGURATION.md) for settings and paths, or [make your own sound pack](docs/SOUND_PACKS.md) from OGG audio and a JSON timing map.

## Help and FAQ

<details>
<summary><strong>Do I need a mechanical keyboard? Does Linux work on Wayland?</strong></summary>

Any ordinary keyboard works; the sound is added in software. Linux reads evdev below Wayland/X11, using a keyboard-only device rule rather than separate desktop-specific capture.

</details>

<details>
<summary><strong>Does it record what I type?</strong></summary>

Normal playback stores no typed text, logs no key names and sends no network requests. Explicit update checks contact GitHub without sending keyboard events or settings. Global keyboard permission is sensitive, so grant it only to trusted software. Unix benchmark mode prints mapped key names and is for controlled tests. [Privacy and security](SECURITY.md)

</details>

<details>
<summary><strong>No sound, missing sounds or a delay?</strong></summary>

Check that Klicky is running, isn't paused, and has a nonzero volume. On macOS, check Input Monitoring for the installed binary and any additional permission macOS requests. Try laptop speakers or wired output to compare: Bluetooth can add noticeable delay.

The [troubleshooting guide](docs/TROUBLESHOOTING.md) covers permissions, startup and audio recovery. If sounds still drop out, [report a bug](https://github.com/Muneer320/klicky/issues/new/choose) with your OS, output device and what happened.

</details>

<details>
<summary><strong>How do I update?</strong></summary>

Run `klicky update --check` to see the latest stable release, or `klicky update` to choose the supported update route. It asks before opening the installer or package manager. Microsoft Store manages its own copy; source and portable installs keep their manual update steps. For a downloaded Arch package, download the newer release package and install it with `sudo pacman -U`; repository-backed installs can use the updater. Settings and custom sounds are preserved.

On v0.6.1 or earlier, use your original installer or package manager once to get the updater. Standalone Windows installs still need the [full CLI path](docs/CLI.md#find-the-executable). [Update details](docs/INSTALLATION.md#centralized-update-command).

</details>

<details>
<summary><strong>How do I uninstall, including desktop controls?</strong></summary>

**Microsoft Store:** quit Klicky and uninstall it through **Settings → Apps → Installed apps**. Store removal clears package-private settings and custom packs, so back them up first. [Store data and removal](docs/INSTALLATION.md#microsoft-store).

For installations made with the download helpers:

**Linux/macOS**

```bash
curl -fsSL https://klicky.muneer320.tech/uninstall.sh | bash
```

**Windows installer**

```powershell
irm https://klicky.muneer320.tech/uninstall.ps1 | iex
```

These stop Klicky and remove the engine and its bundled desktop controls. If you installed the optional source-built Linux tray, [remove it separately](docs/LINUX_TRAY.md#login-startup-upgrade-and-removal). Settings and custom packs stay unless you choose [purge removal](docs/INSTALLATION.md#uninstall).

Installed with Homebrew or Scoop? Use [package-manager removal](docs/INSTALLATION.md#package-manager-removal) instead. Portable Windows copies have [separate removal steps](docs/INSTALLATION.md#uninstall).

</details>

## Explore the project

Klicky uses native keyboard input on each OS and prepares audio before you type. Linux/macOS use a resident daemon; Windows uses a native tray coordinator. They share sound-pack decoding and cached audio. Read the [architecture guide](docs/ARCHITECTURE.md) for the diagram, module map and platform details, or the [performance guide](docs/BENCHMARKS.md) for measurements and methodology.

| I want to… | Start here |
|---|---|
| Install, configure or troubleshoot | [The website field guide](https://klicky.muneer320.tech/guide.html) |
| Browse all guides | [Documentation index](docs/README.md) |
| Look up commands or configuration | [CLI](docs/CLI.md) · [Configuration](docs/CONFIGURATION.md) |
| Add recordings or desktop integration | [Sound packs](docs/SOUND_PACKS.md) · [Omarchy](docs/OMARCHY.md) |
| Understand or contribute code | [Build, test and contribute](CONTRIBUTING.md) · [Open issues](https://github.com/Muneer320/klicky/issues) |
| Explore the character or use artwork | [Klicky's story](docs/CHARACTER.md) · [Artwork](assets/branding) |
| Check releases and project history | [Releases](https://github.com/Muneer320/klicky/releases) · [Changelog](CHANGELOG.md) |

I first saw [Sauhard Gupta's original macOS project](https://github.com/Sauhard74/klicky) running on a Mac and wanted it on my Omarchy machine. So I adapted it for Linux, then kept going until Windows joined in. [Read the development story.](https://muneer320.tech/projects/klicky/) · [About me](https://muneer320.tech/)

## Contributors

Klicky keeps growing thanks to the people sharing code, documentation, fixes and testing. Thank you!

<p align="center">
<!-- contributor-avatars -->
<a href="https://github.com/Muneer320"><img src="https://github.com/Muneer320.png?size=96" width="48" height="48" alt="Muneer320" title="Muneer320"></a>
<a href="https://github.com/trippusultan"><img src="https://github.com/trippusultan.png?size=96" width="48" height="48" alt="trippusultan" title="trippusultan"></a>
<a href="https://github.com/Sauhard74"><img src="https://github.com/Sauhard74.png?size=96" width="48" height="48" alt="Sauhard74" title="Sauhard74"></a>
<a href="https://github.com/akshaj658"><img src="https://github.com/akshaj658.png?size=96" width="48" height="48" alt="akshaj658" title="akshaj658"></a>
<a href="https://github.com/erdellll"><img src="https://github.com/erdellll.png?size=96" width="48" height="48" alt="erdellll" title="erdellll"></a><br>
<a href="https://github.com/givi588"><img src="https://github.com/givi588.png?size=96" width="48" height="48" alt="givi588" title="givi588"></a>
<a href="https://github.com/EhsanAzish80"><img src="https://github.com/EhsanAzish80.png?size=96" width="48" height="48" alt="EhsanAzish80" title="EhsanAzish80"></a>
<a href="https://github.com/adembilge"><img src="https://github.com/adembilge.png?size=96" width="48" height="48" alt="adembilge" title="adembilge"></a>
<a href="https://github.com/alexgdemier"><img src="https://github.com/alexgdemier.png?size=96" width="48" height="48" alt="alexgdemier" title="alexgdemier"></a>
<a href="https://github.com/amritkang165"><img src="https://github.com/amritkang165.png?size=96" width="48" height="48" alt="amritkang165" title="amritkang165"></a><br>
<a href="https://github.com/forsakenhug"><img src="https://github.com/forsakenhug.png?size=96" width="48" height="48" alt="forsakenhug" title="forsakenhug"></a>
<a href="https://github.com/iyazici00"><img src="https://github.com/iyazici00.png?size=96" width="48" height="48" alt="iyazici00" title="iyazici00"></a>
<a href="https://github.com/Nandaninaulaa"><img src="https://github.com/Nandaninaulaa.png?size=96" width="48" height="48" alt="Nandaninaulaa" title="Nandaninaulaa"></a>
<a href="https://github.com/Yurii201811"><img src="https://github.com/Yurii201811.png?size=96" width="48" height="48" alt="Yurii201811" title="Yurii201811"></a>
<a href="https://github.com/20vaidehiv-lgtm"><img src="https://github.com/20vaidehiv-lgtm.png?size=96" width="48" height="48" alt="20vaidehiv-lgtm" title="20vaidehiv-lgtm"></a><br>
<a href="https://github.com/zgy"><img src="https://github.com/zgy.png?size=96" width="48" height="48" alt="zgy" title="zgy"></a>
<a href="https://github.com/ethereal19"><img src="https://github.com/ethereal19.png?size=96" width="48" height="48" alt="ethereal19" title="ethereal19"></a>
<a href="https://github.com/polu1907"><img src="https://github.com/polu1907.png?size=96" width="48" height="48" alt="polu1907" title="polu1907"></a>
<a href="https://github.com/flaviomartil"><img src="https://github.com/flaviomartil.png?size=96" width="48" height="48" alt="flaviomartil" title="flaviomartil"></a>
<a href="https://github.com/jay23606"><img src="https://github.com/jay23606.png?size=96" width="48" height="48" alt="jay23606" title="jay23606"></a><br>
<a href="https://github.com/Sanjai-Gopal"><img src="https://github.com/Sanjai-Gopal.png?size=96" width="48" height="48" alt="Sanjai-Gopal" title="Sanjai-Gopal"></a>
<a href="https://github.com/suirindo"><img src="https://github.com/suirindo.png?size=96" width="48" height="48" alt="suirindo" title="suirindo"></a>
<a href="https://github.com/Bedang-das"><img src="https://github.com/Bedang-das.png?size=96" width="48" height="48" alt="Bedang-das" title="Bedang-das"></a>
<a href="https://github.com/chandanganta"><img src="https://github.com/chandanganta.png?size=96" width="48" height="48" alt="chandanganta" title="chandanganta"></a>
<a href="https://github.com/mourya-2007"><img src="https://github.com/mourya-2007.png?size=96" width="48" height="48" alt="mourya-2007" title="mourya-2007"></a><br>
<a href="https://github.com/dmoulishaa-27"><img src="https://github.com/dmoulishaa-27.png?size=96" width="48" height="48" alt="dmoulishaa-27" title="dmoulishaa-27"></a>
<a href="https://github.com/Meenu55"><img src="https://github.com/Meenu55.png?size=96" width="48" height="48" alt="Meenu55" title="Meenu55"></a>
<!-- /contributor-avatars -->
</p>

[Meet the contributors and their work](CONTRIBUTORS.md) · [Find a task](https://github.com/Muneer320/klicky/issues/396) · [Make your first contribution](CONTRIBUTING.md)

New here? Start with the [community welcome](https://github.com/Muneer320/klicky/discussions/166), then read about [winter programs](https://github.com/Muneer320/klicky/discussions/456), [using the tracker and board](https://github.com/Muneer320/klicky/discussions/457), or [preparing your first PR](https://github.com/Muneer320/klicky/discussions/458).

[MIT license](LICENSE) · [Acknowledgements and third-party credits](ACKNOWLEDGEMENTS.md). Third-party notices are included with packaged downloads.
