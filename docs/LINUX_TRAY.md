# Linux tray controls (optional source helper)

[Installation](INSTALLATION.md) · [CLI contract](CLI.md) · [Architecture](ARCHITECTURE.md)

`klicky-tray` adds a native menu to desktops with StatusNotifierItem and D-BusMenu support. It is a separate controller for an existing Klicky engine, not another audio engine. The v0.8.0 source archive includes it; normal engine packages and installers do not install or enable it automatically.

The v0.9.0 helper includes **Check for updates** and an **Update…** terminal handoff. Checking is read-only; applying an update requires confirmation in the terminal. The v0.8.0 helper supports the read-only check only.

## Build and install

Use Linux, Rust 1.87 or newer, Python 3, `/bin/sh`, an existing Klicky engine installation, and a graphical user session with a compatible tray host and session D-Bus. Use the CLI from this checkout: it includes Linux service-child cleanup when the helper cancels a request. An older packaged CLI can provide the menu contract but cannot gain that cleanup from the helper alone; a hung, independently grouped `systemctl` may survive cancellation. The helper uses `ksni` 0.3.8 with Tokio/zbus and has its own lockfile. It does not add GTK, Qt or tray libraries to the default engine build. Your desktop supplies the native menu renderer.

From a checkout containing this helper, with the engine's [source build prerequisites](INSTALLATION.md) installed:

```sh
cargo build --release --locked --target-dir target
python3 scripts/install-linux-tray.py \
  --cli "$(pwd)/target/release/klicky"
```

This uses the updated CLI without replacing an existing engine installation. Keep the checkout and built CLI at that path, or install the updated CLI and pass its absolute installed path. The installer builds only the helper and uses Cargo's reported executable path, including configured target directories. For an already built helper, pass `--binary PATH` explicitly. Installation starts neither the helper nor playback. Open **Klicky controls** from the application menu to start the helper. A missing/incompatible CLI produces an unavailable state with controls disabled; it does not silently install or start an engine.

Only one copy of this helper can run per session. On Omarchy, choose either Klicky Bar or this tray helper as your visible controller; stop/disable the other controller using its own setup instructions. The installer does not change another bar's configuration.

## Controls and confirmed state

The menu shows Running, Paused, Stopped, Starting or unresponsive, or Unavailable. Pause/Resume, volume presets and sound-pack choices refresh from `klicky status --json`; matching actions are disabled. Volume and pack changes use the CLI's existing persistence. A failed or timed-out request displays an error and refreshes rather than claiming success. A timeout can occur after an engine accepted a command, so refresh before retrying.

Unusable sound-pack directory names are omitted from the choices without disabling playback controls. Up to 256 usable choices are shown; names are escaped/truncated for display while commands retain their exact original arguments.

- **Start playback / Stop playback** control the engine.
- **Start playback at login** changes the engine's startup preference only. Enabling it does not start playback now.
- **Quit tray helper (keep playback)** removes only the controller. It neither stops the engine nor changes startup.
- **Check for updates** runs only `klicky update --check` after an explicit click. Results appear in the menu. It never installs updates, changes files or runs automatic checks.
- **Update…** opens `klicky update` in a terminal. Klicky checks the release and explains the route there. If the route requires confirmation, answer in the terminal. Closing or cancelling the prompt leaves the update unapplied.

The tray tries `xdg-terminal-exec`, then `x-terminal-emulator -e` if the first launcher is missing. Set `KLICKY_TRAY_UPDATE_TERMINAL` in the helper's environment or pass `--update-terminal PROGRAM` to choose a terminal executable. The launcher must run the command and arguments it receives in an interactive terminal. For a terminal that needs options, use a wrapper such as this one for Foot:

```sh
#!/bin/sh
exec foot --hold "$@"
```

Give the wrapper execute permission and point the terminal setting to its path. **Update…** is disabled while the confirmation command runs, even if the launcher exits first. **Check for updates** works without a terminal.

The terminal command runs independently after launch. Quitting the tray helper does not cancel it or undo a confirmed update. Decline or interrupt a pending confirmation in the terminal itself.

Playback and settings controls remain unavailable until that command finishes, so the updater's saved-state restoration cannot overwrite another choice made through this tray. Read-only update checks, status/output refreshes and quitting the helper remain available. Finish or cancel the terminal command before changing playback through the tray.

For direct runs, a directory-containing relative `--cli` path is anchored to the helper's working directory before the terminal opens, so a wrapper changing directories does not change the executable. Absolute paths and bare command names retain their existing behavior, including `PATH` lookup for bare names.

Audio-output choices appear only when the running engine advertises support. Default-only Linux engines retain the basic controls without an output picker. An audio status query that fails or times out shows a refreshable error while keeping the confirmed playback controls. Device identity comes from the backend and opaque ID, not the display name. A missing remembered device is retained, and **Retry audio (keep Pause)** does not send Resume. This helper does not implement or qualify PipeWire, PulseAudio, ALSA or macOS audio routing.

CLI work runs outside menu callbacks. Each helper-owned command has a deadline (status/audio queries: 5 seconds; controls: 10 seconds; explicit update check: 25 seconds) and bounded stdout/stderr (64 KiB each). Refresh is every 10 seconds and on opening the menu; unchanged snapshots do not republish menus. An explicit action cancels a pending background query. Quitting cancels helper-owned background work and terminates its CLI process group; the independent terminal update described above is excluded. `--refresh-seconds 2..60` adjusts the interval for diagnosis.

## Login startup, upgrade and removal

Helper startup is separate from engine startup and disabled by default:

```sh
python3 scripts/install-linux-tray.py --autostart --cli "$(pwd)/target/release/klicky"
```

This explicitly installs a helper-only login entry with `--wait-for-tray`, allowing the desktop tray host to start later. Run the installer with `--no-autostart` to remove its unchanged helper login entry. Ordinary upgrades retain an existing helper login entry and respect one you deleted; only explicit `--autostart` recreates a missing entry. Quit the helper before upgrading or removing it, then relaunch it after upgrading.

The installer owns only these per-user files:

| File | Purpose |
| --- | --- |
| `~/.local/bin/klicky-tray` | Helper executable |
| `$XDG_DATA_HOME/klicky-tray/klicky.png` | Existing Klicky icon |
| `$XDG_DATA_HOME/klicky-tray/installation.json` | Owned-file hashes |
| `~/.local/bin/.klicky-tray-install.lock` | Shared setup/removal lock; retained after removal |
| `$XDG_DATA_HOME/applications/io.github.muneer320.klicky-tray.desktop` | Application launcher |
| `$XDG_CONFIG_HOME/autostart/io.github.muneer320.klicky-tray.desktop` | Explicitly requested helper startup |

The default XDG data/config homes are `~/.local/share` and `~/.config`, including when the corresponding variables are empty. Overlapping setup/removal commands fail with guidance to retry after the active command finishes. A persistent lock coordinates ownership checks, builds, replacement, rollback and removal; its empty file remains after removal. The installer refuses symlink paths and refuses to overwrite unowned or modified files, including a login entry disabled by your desktop. Back up and resolve a modified helper file before reinstalling. Engine settings, custom packs and engine startup are outside its ownership.

Setup uses same-filesystem hard links for exclusive publication and recovery; unsupported filesystems are refused before moving an existing file. A failed or Ctrl-C-interrupted commit rolls back earlier changes. If another editor changes a destination during recovery, its replacement is preserved. Captured originals, published files and rollback replacements remain at reported `.klicky-tray-*/previous`, `.klicky-tray-*/new` and `.klicky-tray-*/displaced` paths in that destination's parent directory, including after fresh installs, upgrades and removal: an editor with an already-open file can still write to them after the final check. Close any editors or other writers, inspect the reported files and manually remove recovery directories only after accounting for their contents. These are hard links, so unchanged linked contents share storage; old versions consume disk space until you remove them. These checks handle live setup failures and interrupts, not power loss or forcibly killing the process.

```sh
python3 scripts/install-linux-tray.py --remove
```

Removal removes only unchanged files recorded by this installer from their active locations, retaining the recovery files described above. Modified files are preserved with an explanation and an ownership record. The regular engine updater/uninstaller does not currently manage this optional source helper; remove it separately when removing the engine.

## Desktop compatibility and qualification

KDE Plasma and LXQt provide compatible tray hosts. GNOME Shell can use the same helper when a compatible AppIndicator/StatusNotifier extension is enabled for the installed GNOME Shell version. Klicky does not bundle, install, enable or configure that extension. See [GNOME setup and validation](#gnome-shell) before relying on the icon. Bare i3 or another bar needs an SNI host or a separate CLI-based adapter.

### GNOME Shell

The shared helper registers a standard StatusNotifierItem and D-BusMenu; it does not add a GNOME Shell extension. GNOME Shell may therefore run Klicky normally while showing no tray icon until a compatible AppIndicator/StatusNotifier extension is available and enabled.

1. Check whether your distribution already provides tray integration. Review its GNOME desktop packages and extension settings, or inspect the installed extensions with:
   `gnome-extensions list`
   Use `gnome-extensions info EXTENSION_UUID` to inspect the selected extension's state and version.
2. Look for **AppIndicator and KStatusNotifierItem Support** (often packaged under a distribution-specific name). Check the extension release information or its installed `metadata.json` `shell-version` field against the version shown by **Settings → About** or `gnome-shell --version`. For an installed extension, inspect the `metadata.json` belonging to its UUID (commonly under `~/.local/share/gnome-shell/extensions/UUID/` or `/usr/share/gnome-shell/extensions/UUID/`); for example, `sed -n '/"shell-version"/,/]/p' /path/to/metadata.json` displays the declared supported versions.
3. If it is missing or disabled, use your distribution's documented package/extension route or the GNOME Extensions website only if you choose to install it. Do not run an installer command copied from another distribution, and do not change GNOME settings or install an extension without your approval.
4. Sign out and back in, or restart the GNOME Shell session using the method supported by your session. Then open **Klicky controls** and check the menu.

If your distribution already enables a compatible extension, no additional extension installation should be necessary. A listed extension is not proof that it is enabled or compatible: use `gnome-extensions info EXTENSION_UUID` to inspect its state and installed version, then check its release information or `metadata.json` `shell-version` field for compatibility with the running GNOME Shell release. If you choose to enable an already-installed extension, use your distribution's supported settings UI or run `gnome-extensions enable EXTENSION_UUID` after checking the UUID. If the extension is incompatible, update it through the distribution-supported route or use another supported tray host; Klicky does not provide a GNOME-specific extension fallback.

#### GNOME validation record

A real-session qualification must record the distribution and release, GNOME Shell version, Wayland/X11 session type, extension name/version and how it was installed. In that session, verify:

- Menu opens and all playback, Pause/Resume, volume and sound-pack actions update their displayed state.
- **Start playback at login** changes only the engine startup preference. Separately, the optional helper autostart entry launches the controller at sign-in when explicitly installed; removal clears only that helper-owned entry.
- Keyboard navigation reaches every action and submenu; labels, focus and checked/disabled states remain readable in both light and dark themes.
- The icon and menu recover after the supported shell/session restart. Confirm whether a hidden icon, disabled extension or stopped helper caused any initial absence.
- Removal leaves the engine, its settings and unrelated GNOME extensions/settings intact.

Protocol tests, Xvfb and Omarchy/Hyprland sessions do not establish GNOME compatibility. Until a named GNOME session and extension version have been recorded, treat GNOME rendering, keyboard access, restart recovery and login startup as unqualified.

Use `klicky-tray --help` for direct-run options. An absent tray host fails with guidance by default; `--wait-for-tray` stays available until a host appears. If a host disappears after registration, the helper waits for it to return while playback remains unchanged. Direct runs include the Klicky logo as embedded pixmaps; the installer also supplies an absolute PNG path. `--icon NAME_OR_PATH` keeps an explicit theme-name or image-path override, with embedded artwork available to hosts as a fallback. Menu rendering and icon-name preference can vary by tray host.

Native desktop, theme, keyboard-accessibility and hardware typing checks must be recorded separately from protocol tests. X11 virtual-display tests do not establish Wayland, GNOME, physical audio routing or input-to-audible latency support. Leave those qualifications visibly unfinished until performed.

### Hosts with clipped submenus

Plasma 5.27.5 in the X11/Xvfb test session clips a submenu on its first opening
near the screen edge; reopening it positions the cached contents correctly.
The desktop renders and positions these menus. For affected hosts, use the
flat-menu compatibility layout:

```sh
python3 scripts/install-linux-tray.py --flat-menu --cli "$(pwd)/target/release/klicky"
```

Quit the helper before upgrading, then reopen **Klicky controls**. Volume, packs,
supported audio controls and update results appear as labelled sections in one
native menu. The host may scroll a long menu or wrap it into columns; check
reachability with your pack/output list and display size. Keyboard navigation
and checkmarks remain available. Direct runs can use `klicky-tray --flat-menu` too.

Ordinary installer upgrades retain this layout choice, including in the helper
login entry. Use `--submenus` on a later installer run to restore nested menus.
This option does not change another desktop controller or the audio engine.

The helper is opt-in. Omarchy layout, keyboard navigation, typing/audio and host
recovery were qualified in [#247](https://github.com/Muneer320/klicky/pull/247).
Other desktop renderers still need their own native qualification.
