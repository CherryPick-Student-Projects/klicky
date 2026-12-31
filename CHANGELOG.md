# Changelog

All notable changes to Klicky are documented here.

The project follows [Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- Show assignment durations in the contributor tracker and refresh twice daily ([#523](https://github.com/Muneer320/klicky/issues/523)).
- Document the published WinGet package and add its Windows install, upgrade and removal commands to the website ([#93](https://github.com/Muneer320/klicky/issues/93)).

- Improve issue and pull request templates for reproducibility, verification, documentation impact and contributor ownership guidance ([#507](https://github.com/Muneer320/klicky/issues/507)).

- Add an illustrated native macOS menu bar walkthrough with screenshots for the main menu, Sound Pack submenu, and Audio Output submenu ([#388](https://github.com/Muneer320/klicky/issues/388), [#504](https://github.com/Muneer320/klicky/pull/504)).

- Define how per-key overrides resolve against a prepared pack in memory. Playback remains unchanged ([#508](https://github.com/Muneer320/klicky/issues/508)).

- Document macOS Shortcuts actions for Pause and Resume, including executable paths, optional keyboard shortcuts, playback verification and removal ([#382](https://github.com/Muneer320/klicky/issues/382)).

- Add opt-in bounded sound-pack loading for Linux and macOS playback with the `pack-prototype` Cargo feature. Default playback and offline validation are unchanged ([#415](https://github.com/Muneer320/klicky/issues/415)).

- Sample Linux process and main-thread CPU separately with a read-only diagnostic ([#424](https://github.com/Muneer320/klicky/issues/424)).

- Inventory locked Cargo dependencies by target and helper ([#251](https://github.com/Muneer320/klicky/issues/251)).

- Add a read-only GNOME tray session diagnostic with fixture checks ([#204](https://github.com/Muneer320/klicky/issues/204)).

- Add the optional `retro-pulse` synthesized retro electronic example sound pack and reproducible generator under `examples/sound-packs/retro-pulse/` ([#380](https://github.com/Muneer320/klicky/issues/380)).

- Inspect quiet reasons, toggle manual Pause and manage timed Snooze with `klicky quiet` ([#465](https://github.com/Muneer320/klicky/issues/465)).

- Check proposed playback limits with `klicky validate-pack --bounded DIRECTORY` on Linux and macOS. Document legacy pack compatibility and test both policies without changing plain validation ([#415](https://github.com/Muneer320/klicky/issues/415)).

- Link the community welcome, winter-program guide, tracker walkthrough and first-PR guide from the README and website contributor sections ([#459](https://github.com/Muneer320/klicky/issues/459)).

- Add a copyable PowerShell documentation-check command and retain separate APT/website validation guidance ([#369](https://github.com/Muneer320/klicky/issues/369)).

- Cover Windows coordinator, local control and login startup policies with isolated regression tests ([#414](https://github.com/Muneer320/klicky/issues/414)).

- Show configuration and sound locations offline with `klicky paths` and `klicky paths --json` ([#392](https://github.com/Muneer320/klicky/issues/392)).

- Illustrate how to trim a keystroke recording with a waveform and example commands ([#377](https://github.com/Muneer320/klicky/issues/377)).

- Open the native share sheet for individual sound previews where supported and offer a separate copy action when clipboard access is blocked ([#385](https://github.com/Muneer320/klicky/issues/385)).

- Build a sound pack from an OGG recording and a key-by-key slice table with `tools/build_sound_pack.py` ([#394](https://github.com/Muneer320/klicky/issues/394)).

- Add inactive update coordination with private bounded metadata, OS-backed exclusion, crash retry reservations, notification deduplication and a persistent automatic-discovery opt-out; native activation follows separately ([#358](https://github.com/Muneer320/klicky/issues/358)).

- Integrate independent quiet reasons into both engine owners with voice/input fencing and dedicated typed IPC, preserving manual Pause status and installer state; CLI snooze and detector controls follow separately ([#296](https://github.com/Muneer320/klicky/issues/296)).

- Add an inactive update-discovery scheduler with daily success cadence, retry backoff, server cooldowns and local request coalescing; automatic checks are not enabled yet ([#358](https://github.com/Muneer320/klicky/issues/358)).

- Add an inactive shared quiet-state foundation with independent manual Pause, session snooze and microphone reasons; engine and user controls follow separately ([#296](https://github.com/Muneer320/klicky/issues/296)).

- Add an optional Qt Home window for confirmed playback and output status, Pause, Resume, and volume ([#293](https://github.com/Muneer320/klicky/issues/293)).

- Add progressive pack-name and switch-type filters to the website sound room, with an announced result count and empty state ([#386](https://github.com/Muneer320/klicky/issues/386)).

- Add offline sound-pack validation with `klicky validate-pack DIRECTORY` on Linux and macOS ([#393](https://github.com/Muneer320/klicky/issues/393)).

- Summarize local Windows login trials by startup route and load, including polling uncertainty and missing observations ([#62](https://github.com/Muneer320/klicky/issues/62)).

- Document GNOME AppIndicator/StatusNotifier setup, missing-icon diagnosis and the real-session qualification checklist for the optional Linux tray helper ([#204](https://github.com/Muneer320/klicky/issues/204)).

- Recognize completed contributor work with linked credits and a README avatar section ([#400](https://github.com/Muneer320/klicky/issues/400)).

- Thank contributors on the website and link to their maintained credits and available tasks ([#403](https://github.com/Muneer320/klicky/issues/403)).

- Keep the pinned contributor tracker current with open tasks, labels, assignments and pull requests ([#396](https://github.com/Muneer320/klicky/issues/396)).

- Add opt-in static Fish completions for Linux/macOS commands, with per-command flags and manual installation/removal instructions ([#366](https://github.com/Muneer320/klicky/issues/366)).

### Fixed

- Track Explorer across Windows login measurement trials and withhold route comparisons when Explorer is missing or unstable ([#62](https://github.com/Muneer320/klicky/issues/62)).

- Restore current Arch Linux package builds by depending on the split `libgcc` runtime instead of `gcc-libs` ([#534](https://github.com/Muneer320/klicky/issues/534)).

- Use standard JavaScript modules for the Omarchy audio and update helpers so CodeQL can analyze them without Qt-specific parse warnings ([#525](https://github.com/Muneer320/klicky/issues/525)).

- Clear macOS menu status errors when polling recovers and keep explicit action failures visible ([#506](https://github.com/Muneer320/klicky/issues/506)).

- Limit Edge asset metadata to filenames, sizes and hashes, derive the public revision directly from Git and verify the run, attempt and tree before unpacking each platform payload ([#505](https://github.com/Muneer320/klicky/pull/505), [#498](https://github.com/Muneer320/klicky/issues/498)).

- Reject quiet CLI replies that contradict a Snooze request or cancellation ([#489](https://github.com/Muneer320/klicky/issues/489)).

- Complete `validate-pack` and its directory argument in Fish ([#478](https://github.com/Muneer320/klicky/issues/478)).

- Match command copy labels to their accessible names and hide a successful preview retry when focus leaves ([#485](https://github.com/Muneer320/klicky/issues/485)).

- Keep key names and CLI placeholders in contributor tracker code spans ([#483](https://github.com/Muneer320/klicky/issues/483)).

- Skip silent sound sources during muted typing on Linux and macOS ([#490](https://github.com/Muneer320/klicky/issues/490)).

- Stop queued and playing Windows sounds on mute so they cannot resume after a quick unmute ([#487](https://github.com/Muneer320/klicky/issues/487)).

- Ignore query strings in local Markdown paths and skip external URLs regardless of scheme casing, including protocol-relative URLs ([#371](https://github.com/Muneer320/klicky/issues/371), [#481](https://github.com/Muneer320/klicky/issues/481)).

- Clarify platform-specific sound paths, runtime files and macOS audio selection in the manual ([#368](https://github.com/Muneer320/klicky/issues/368)).

- Improve Linux source-link targets and mobile hero text contrast with a subtle frosted surface ([#420](https://github.com/Muneer320/klicky/issues/420)).

- Show actionable errors when selecting missing sound packs, including a `klicky list` hint for long pack names (fixes [#390](https://github.com/Muneer320/klicky/issues/390)).

- Clarify separate removal of the optional Linux tray and fix the Windows sound-pack help link ([#421](https://github.com/Muneer320/klicky/issues/421)).

- Release Waybar, i3blocks and Polybar client pipe readers after command timeouts by stopping the command's process group, so descendants holding stdout or stderr no longer retain threads until they exit ([#412](https://github.com/Muneer320/klicky/issues/412)).

- Query the live daemon before loading saved configuration in `status --json`, so a malformed config file no longer hides confirmed live pack, volume and Pause state ([#417](https://github.com/Muneer320/klicky/issues/417)).

- Generate README and website contributor avatars from the canonical credits, reject generated-output drift in PRs, and replace avatar synchronization PRs with dedicated-App commits so contributors only maintain their credit entry ([#425](https://github.com/Muneer320/klicky/issues/425)).

- Keep the website install hint in sync with the selected operating system, including direct links ([#370](https://github.com/Muneer320/klicky/issues/370)).

- Name the command in website copy feedback and announce repeated copies without moving focus ([#364](https://github.com/Muneer320/klicky/issues/364)).

- Keep Windows installer and tray-update checksum verification working when PowerShell cannot load `Get-FileHash` ([#357](https://github.com/Muneer320/klicky/pull/357)).

- Include the affected sound pack directory in Unix pack-listing errors while preserving the original filesystem error ([#365](https://github.com/Muneer320/klicky/issues/365)).

- Escape Windows output-device, active-output and output-error menu labels exactly once in the tray menu, so ampersands in device names render literally once instead of twice ([#419](https://github.com/Muneer320/klicky/issues/419)).

### Changed

- Add regression coverage for Unix update recovery after failure or interruption ([#413](https://github.com/Muneer320/klicky/issues/413)).

- Keep per-event Unix latency aggregation constant-time while retaining exact end-of-run percentiles ([#418](https://github.com/Muneer320/klicky/issues/418)).

- Separate planning and reserved work from blocked tasks and external dependencies in the contributor tracker ([#396](https://github.com/Muneer320/klicky/issues/396)).

- Build the Windows qualification tool’s portable CLI without playback dependencies on Linux and macOS ([#251](https://github.com/Muneer320/klicky/issues/251)).

- Refresh the shared README and website social poster with the simplified Klicky artwork and matching image descriptions ([#360](https://github.com/Muneer320/klicky/pull/360)).

- Refresh the root and Linux tray lockfiles to Serde 1.0.230 after 1.0.229 was yanked; retain all dependency-audit checks and exceptions unchanged ([#361](https://github.com/Muneer320/klicky/pull/361)).

- Align stable downloads, the installer bootstrap and desktop-helper guides with [v0.9.0](https://github.com/Muneer320/klicky/releases/tag/v0.9.0).

## 0.9.0 - 2026-12-09

### Added

- Add a shared [Klicky verification skill](.agents/skills/verify-klicky/SKILL.md) with an executable offline pack-validation journey, retained evidence and a Windows desktop feature map ([#339](https://github.com/Muneer320/klicky/pull/339)).

- Add optional versioned JSON for explicit update checks and compatible structured bar consumers, preserving human output and installation-owner handoff (fixes [#328](https://github.com/Muneer320/klicky/issues/328)).

- Add Windows `klicky validate-pack DIRECTORY`, an offline check of a sound-pack folder that reuses the bounded loader and changes nothing ([#311](https://github.com/Muneer320/klicky/pull/311), fixes [#306](https://github.com/Muneer320/klicky/issues/306))
- Add a worked sound-pack example that converts a recording to OGG, measures a slice in milliseconds and maps it to several keys ([#312](https://github.com/Muneer320/klicky/pull/312), fixes [#305](https://github.com/Muneer320/klicky/issues/305))
- Add an explicit read-only update check to the Omarchy popup, with bounded output, timeout/retry feedback and unchanged playback controls ([#288](https://github.com/Muneer320/klicky/pull/288), fixes [#217](https://github.com/Muneer320/klicky/issues/217))
- Show confirmed playback and Pause in plain Linux/macOS status and label saved settings when stopped ([#284](https://github.com/Muneer320/klicky/pull/284), fixes [#274](https://github.com/Muneer320/klicky/issues/274))
- Optional Linux tray update handoff with terminal confirmation, stable CLI paths and protected playback controls ([#272](https://github.com/Muneer320/klicky/pull/272))
- Add an explicit macOS menu update check with version and installation guidance ([#280](https://github.com/Muneer320/klicky/pull/280))
- Optional Polybar playback controls with confirmed pause/resume actions and status reporting ([#261](https://github.com/Muneer320/klicky/pull/261))
- Opt-in update controls for Polybar, Waybar and i3blocks: explicit checks, progress/results and a terminal handoff to the existing update confirmation ([#262](https://github.com/Muneer320/klicky/pull/262), [#263](https://github.com/Muneer320/klicky/pull/263), [#265](https://github.com/Muneer320/klicky/pull/265), integrated through [#267](https://github.com/Muneer320/klicky/pull/267))

### Changed

- Link Linux tray/bar setup, shared bar-client maintenance and AUR preparation from the documentation index, and document the full helper-icon export sequence ([#256](https://github.com/Muneer320/klicky/issues/256)).

- Mark post-v0.8.0 CLI status and desktop-helper update controls as Unreleased in the user guides ([#344](https://github.com/Muneer320/klicky/issues/344)).

- Keep Windows tray receipt admission, confirmation deadlines, reply settlement and busy/loading derivation in one module while retaining native timers and presentation in the desktop adapter ([#342](https://github.com/Muneer320/klicky/pull/342), fixes [#338](https://github.com/Muneer320/klicky/issues/338)).

- Lint website and branding JavaScript with the Cloudflare Oxlint preset in local development and relevant CI jobs ([#335](https://github.com/Muneer320/klicky/pull/335)).

- Return Windows license and source-file inventory explicitly to the portable builder, retaining its existing admission and provenance checks (fixes [#329](https://github.com/Muneer320/klicky/issues/329)).

- Represent Windows transaction payloads and tray receipts by operation type, and build native menus from an immutable snapshot ([#325](https://github.com/Muneer320/klicky/pull/325), fixes [#318](https://github.com/Muneer320/klicky/issues/318) and [#319](https://github.com/Muneer320/klicky/issues/319)).

- Generate standalone bar adapters from one shared engine client, aligning status validation while preserving single-file installation and per-bar controls ([#324](https://github.com/Muneer320/klicky/pull/324), fixes [#321](https://github.com/Muneer320/klicky/issues/321)).
- Simplify input, IPC, playback and Windows pack-discovery control flow while preserving filtering, deadlines and playback state, and remove repetitive engine comments ([#255](https://github.com/Muneer320/klicky/issues/255)). Follow-up cleanup removes redundant Unix polling and Windows menu scopes ([#343](https://github.com/Muneer320/klicky/pull/343)).
- Add the released v0.8.0 audio-output commands, the optional `[audio_output]` setting and a short Pause, mute, Stop and Quit summary to the field guide's CLI and configuration sections, and stack the four guide tables' rows on narrow screens instead of scrolling sideways ([#223](https://github.com/Muneer320/klicky/issues/223)).
- Build Arch CI packages from the repository owning the tested commit, including fork pull requests and fork-only merge commits, while retaining canonical release metadata ([#309](https://github.com/Muneer320/klicky/pull/309)).
- Use Windows Known Folders through the existing Windows bindings to reduce dependencies while preserving data paths and update routing ([#308](https://github.com/Muneer320/klicky/pull/308), part of [#251](https://github.com/Muneer320/klicky/issues/251)).
- Reuse the publisher's staged website files for local previews, including root and `/klicky/` routes and the branded HTTP 404 page ([#307](https://github.com/Muneer320/klicky/pull/307), related to [#254](https://github.com/Muneer320/klicky/issues/254)).

- Ask authors of app or website UI changes to include screenshots or a short recording in the pull request description, with platform context and clearly labelled previews ([#294](https://github.com/Muneer320/klicky/pull/294)).
- Keep published benchmark evidence focused on aggregate measurements and reproducible methodology (part of [#254](https://github.com/Muneer320/klicky/issues/254))
- Use a single contribution workflow and retire automated cross-repository integration while retaining the contribution board ([#290](https://github.com/Muneer320/klicky/issues/290))
- Remove unreachable fallback branches from the Linux/macOS engine while retaining the compiled audio paths and public audio helpers (part of [#255](https://github.com/Muneer320/klicky/issues/255))
- Add a root contributor and agent guide with task-based verification, autonomous routine work and concise platform/security boundaries ([#287](https://github.com/Muneer320/klicky/pull/287), part of [#253](https://github.com/Muneer320/klicky/issues/253))
- Document `pause`, `resume`, `status --json` and `service autostart enable|disable` in `docs/klicky.1`, including status deadlines and managed-service boundaries ([#281](https://github.com/Muneer320/klicky/pull/281), part of [#219](https://github.com/Muneer320/klicky/issues/219), [#278](https://github.com/Muneer320/klicky/issues/278))
- Clarify sound-pack range handling and Windows preparation limits in the authoring guide ([#275](https://github.com/Muneer320/klicky/pull/275), part of [#219](https://github.com/Muneer320/klicky/issues/219))
- Remove the unused direct macOS Cocoa dependency and scope direct libc to Linux/macOS ([#264](https://github.com/Muneer320/klicky/pull/264), [#266](https://github.com/Muneer320/klicky/pull/266), integrated through [#267](https://github.com/Muneer320/klicky/pull/267))
- Select CI components and CodeQL languages from changed paths, reuse trusted Rust/tool caches and retain full scheduled/manual coverage, both Mac architectures and clean release builds ([#269](https://github.com/Muneer320/klicky/pull/269))
- Validate stable releases before protected APT promotion, audit the independent Windows qualification lockfile and refresh its yanked development dependency ([#269](https://github.com/Muneer320/klicky/pull/269))

### Fixed

- Check Markdown link targets behind linked images and labels containing nested or escaped brackets, which the documentation checker skipped ([#352](https://github.com/Muneer320/klicky/pull/352)).
- Preserve LF bytes for SVG branding sources in Windows checkouts so helper-icon provenance hashes match the committed artwork ([#254](https://github.com/Muneer320/klicky/issues/254)).

- Update `serde_json` to 1.0.157 in all three Rust lockfiles, including the qualification tool's exact pin, to resolve RUSTSEC-2026-0649, RUSTSEC-2026-0650 and RUSTSEC-2026-0659 ([#346](https://github.com/Muneer320/klicky/issues/346)).
- Check inline Markdown links with balanced or escaped parentheses without truncating their destinations, and keep malformed links from hiding later targets or causing repeated suffix copies ([#273](https://github.com/Muneer320/klicky/issues/273)).

- Retain Unix sound packs until cancelled sources release their PCM, reclaim them on the settings worker, and bound pending retirement without blocking playback controls ([#341](https://github.com/Muneer320/klicky/pull/341), fixes [#337](https://github.com/Muneer320/klicky/issues/337)).

- Bound Linux update ownership probes with one two-second budget, capped output and owned process cleanup; report limit failures with retry guidance instead of guessing an installation route ([#340](https://github.com/Muneer320/klicky/pull/340), fixes [#336](https://github.com/Muneer320/klicky/issues/336)).

- Own the macOS supplementary media-key worker and native resources, report nonfatal setup failures, and recover from the correct timeout event (fixes [#327](https://github.com/Muneer320/klicky/issues/327)).

- Bootstrap migrated macOS LaunchAgents after unloading their old definition so `service start` can restore playback ([#322](https://github.com/Muneer320/klicky/pull/322), fixes [#315](https://github.com/Muneer320/klicky/issues/315)).
- Bound service-command pipe reads and output after leader exit, retaining process-group ownership through cleanup ([#323](https://github.com/Muneer320/klicky/pull/323), fixes [#317](https://github.com/Muneer320/klicky/issues/317)).
- Prepare Unix pack/volume changes off the control loop with bounded queues, cancellation and serialized settings writes; silence playback before waiting for workers during shutdown, and share Linux/macOS playback dispatch while retaining native recovery ([#326](https://github.com/Muneer320/klicky/pull/326), fixes [#316](https://github.com/Muneer320/klicky/issues/316) and [#320](https://github.com/Muneer320/klicky/issues/320)).

- Show the failing `config.json` or `sound.ogg` path and the original cause when a sound pack cannot be loaded (fixes [#304](https://github.com/Muneer320/klicky/issues/304)).
- Run Windows qualification tooling checks when included sound-pack child sources change, preserving the existing native jobs and docs-only exclusions (identified in [#254](https://github.com/Muneer320/klicky/issues/254))
- Use checked-in executable fixtures for Linux tray subprocess tests to avoid rewriting scripts immediately before execution while retaining argument and audio-error coverage ([#286](https://github.com/Muneer320/klicky/pull/286))
- Include the selected configuration pathname in Unix and Windows load errors while retaining original causes, file safety checks and invalid file contents ([#285](https://github.com/Muneer320/klicky/pull/285), fixes [#279](https://github.com/Muneer320/klicky/issues/279))
- Skip the conventional repository-root `.venv` during documentation validation and ignore its untracked files in Git while retaining checks on ordinary and nested directories ([#282](https://github.com/Muneer320/klicky/pull/282), fixes [#277](https://github.com/Muneer320/klicky/issues/277))
- Keep sound-pack slices aligned to complete audio frames so stereo samples preserve their left and right channels ([#271](https://github.com/Muneer320/klicky/pull/271))
- Keep already-loud slices unattenuated in website listening examples, matching app normalization while preserving preview sequencing and encoding (fixes [#330](https://github.com/Muneer320/klicky/issues/330)).

## 0.8.0 - 2026-12-03

### Added

- Remember Klicky's own audio output on Linux and macOS, with output enumeration, availability, system-default selection and Pause-preserving recovery
- Audio-output selection and retry controls in the macOS menu and Omarchy bar
- Optional Linux tray controls and Waybar/i3blocks adapters
- Windows standalone installer support for the current user's PATH

### Fixed

- Keep Omarchy controls steady during polling, volume dragging and other menu interactions; preserve an open output picker's selected row during refresh
- Use canonical Klicky artwork in desktop bars and menu helpers
- Bound Unix IPC and audio requests, serialize settings writes and preserve manual Pause across output recovery
- Preserve native sink channel maps and initialize complete PCM frames before playback
- Recover installer edits safely, handle special characters in launcher paths and notify terminals after Windows PATH removal

### Changed

- Refresh clap, TOML and the optional tray dependency while retaining the Rust 1.87 baseline
- Audit the optional tray lockfile with three specifically accepted maintenance notices; all other warnings and vulnerabilities remain fatal


## 0.7.0 - 2026-11-21

### Fixed

- Wait for Windows uninstaller log cleanup before purging settings and installer data

### Added

- Explicit `klicky update --check` and confirmed `klicky update` handoffs that keep recognized installations under their existing installer or package manager
- Windows tray update checks with silent notifications and installation-channel guidance

### Changed

- Preserve running/paused choices during update handoffs and keep stopped copies stopped
- Add curl to Linux package dependencies for explicit HTTPS update checks; normal playback stays offline
- Add a documentation index, consolidate artwork/release instructions and refresh installation and privacy guidance
- Refresh compatible Rust dependencies, GitHub Actions and Swift CodeQL coverage

## 0.6.1 - 2026-11-16

### Fixed

- Remove Klicky Bar through Omarchy’s native plugin manager during full Linux uninstallation, and clean older toggle entries from every bar section
- Keep the legacy Omarchy toggle beside the clock and prevent duplicate native/legacy controls

### Changed

- Consolidate Omarchy setup/removal guidance and move current macOS media-key details into the architecture reference

## 0.6.0 - 2026-11-16

### Added

- macOS menu playback controls for pause/resume, volume, sound packs, service start/stop and independent login startup
- Linux/macOS pause/resume, structured playback status and login-startup commands that preserve the current session
- Klicky Bar for Omarchy 4.5: themed playback controls, sound packs, volume, engine/login controls and remembered bar placement

### Fixed

- Keep macOS menu requests asynchronous, bound subprocess time and output, and display command failures
- Honor Klicky Bar’s configured engine path when an older system package shadows a local installation
- Keep Arch package upgrade/removal guards active before transaction changes

## 0.5.0 - 2026-11-07

### Added

- Windows 11 x64 support with passive Raw Input, native tray controls, protected local IPC, opt-in login startup and supervised audio recovery
- Unsigned Windows portable and per-user installer packages with build identity, bundled notices and guarded update/removal
- Read-only Windows diagnostics for aggregate input and playback counters
- Native macOS installation, menu helper and removal checks on Intel and Apple Silicon CI runners

### Changed

- Established Klicky's mascot identity across application marks, documentation and a two-page website with an on-site field guide
- Added CLI/configuration references, platform-aware architecture diagrams and a new 1280 × 640 social preview

- Extracted shared library boundaries while preserving the Linux/macOS engine and platform backends
- Simplified the README and added expandable installation, FAQ and troubleshooting guides
- Added one-command installation entry points with default macOS/Omarchy desktop controls and automatic startup
- Added one-command uninstallers that remove installed desktop controls and optionally purge personal data
- Refreshed the product website and social image, with playable previews of all ten bundled packs

### Fixed

- Recover inactive Windows installations when their control executable is missing, while preserving settings and foreign startup entries
- Prevent Windows background launch from holding PowerShell captured output open
- Read Windows uninstall registration independently of caller PSDrives and forward removal switches correctly
- Recognize macOS launchd's unloaded-service response so first startup and removal can proceed
- Preserve existing macOS sound files without treating skipped copies as failed upgrades
- Mark the Unix download installers and uninstaller executable for use from a checkout

## 0.4.0 - 2026-10-11

### Added

- Signed amd64 APT repository publication through GitHub Pages
- Deb822 source configuration with a repository-specific `Signed-By` key
- End-to-end APT index, signature, and package-discovery validation
- `klicky service enable|disable|start|stop|status` for systemd user services on Linux and LaunchAgents on macOS
- macOS source installer that installs the binary and sound packs and enables login startup
- Optional Swift menu bar control with a separate login LaunchAgent for toggling Klicky on macOS
- macOS CI compilation check for the menu bar helper

### Changed

- Consolidated contributor setup and removed unused website/archive source files; APT integration checks now derive the expected candidate version from the input package
- Rebuilt the Pages landing page with an interactive key illustration, platform-specific installation paths, sound-pack reference, and explicit benchmark limits while retaining signed APT archive links
- Documented Linux and macOS installation, login startup, and service controls in the README and manual page
- Current-source status reports `running: yes` only for a matching live-daemon IPC response; `process exists` separately reports PID liveness without implying input or audio health

### Fixed

- Updated the locked anyhow dependency to 1.0.103 for RUSTSEC-2026-0190
- Prevent extreme custom sound-pack timing ranges from overflowing sample offsets and crashing the daemon
- Daemon stop waits up to three seconds for confirmed process exit and reports shutdown failures instead of treating IPC delivery as success
- A persistent ownership lock serializes startup and PID/socket cleanup; only the owning daemon removes runtime state, including after initialization failures
- Service start and enable verify daemon responsiveness after the service manager returns; status reports event-loop responsiveness separately from PID-based running state
- Regression coverage for rapid stop/start, stale or missing runtime state, stalled shutdown, invalid acknowledgments, and service readiness
- Reject mismatched or stale PID acknowledgments in status and service readiness checks
- macOS service startup validates `~/.local/bin/klicky` instead of registering a temporary invoking executable, and refreshes older LaunchAgents
- macOS daemon LaunchAgents restart unsuccessful exits with a 30-second throttle; intentional stops unload the job to cancel pending retries without removing login startup

## 0.3.0 - 2026-10-03

### Added

- User-overridable system sound packs under `/usr/share/klicky/sounds`
- Explicit MIT ownership notice for bundled sound assets
- Arch Linux `PKGBUILD` and generated `.SRCINFO`
- Debian package metadata, maintainer scripts, changelog, and manual page
- Clean-environment Arch and Debian package CI
- Tag-driven package release assets and SHA-256 checksums

### Changed

- Completed Cargo metadata for native distribution packages
- Distribution services run the package-managed `/usr/bin/klicky` binary

## 0.2.0 - 2026-10-03

### Added

- Native Linux input through `evdev`
- Wayland and X11 support through one display-server-independent backend
- Linux modifier, navigation, numpad, and media-key mapping
- Keyboard-only udev access rule
- Default-target systemd user service
- Optional Omarchy center-bar toggle
- Linux and macOS CI
- Focused tests for key mapping, key-down filtering, ignored buttons, and audio normalization
- Architecture, benchmark, sound-pack, security, and contribution documentation

### Changed

- Upgraded playback from Rodio 0.19 to Rodio 0.22
- Replaced per-key detached sinks with one persistent mixer
- Requested 256-frame output with 512, 1024, and device-selected fallbacks
- Normalized quiet per-key samples at pack load time with a 6x gain ceiling
- Scoped macOS-only dependencies to macOS builds
- Made CLI copy platform-neutral

### Fixed

- Runtime PID and socket files now live in a private runtime directory with owner-only permissions
- Input-reader failure now terminates the daemon so systemd can restart and rediscover devices
- Linux builds no longer attempt to link Apple frameworks
- Quiet sound packs now remain audible without globally overdriving loud packs
- Linux audio buffering no longer defaults to the previously observed 25 ms control delay
- Fallible IPC line reads no longer use an iterator pattern that could repeat errors forever

## 0.1.0

Initial upstream implementation by Sauhard Gupta:

- macOS global keyboard listener
- Mechanical keyboard sound playback
- Predecoded per-key sample cache
- Runtime switching and volume control
- Unix socket IPC
- macOS function and media-key support
- Included sound packs
