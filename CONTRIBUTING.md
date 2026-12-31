# Contributing

Thank you for helping improve Klicky. Small, focused changes are easier to test across input stacks and operating systems than broad rewrites.

The [contributor and agent guide](AGENTS.md) maps repository boundaries, verification
commands and evidence requirements. Read it alongside the workflow below.

New to the product? Start with the [field guide](https://klicky.muneer320.tech/guide.html). For presentation work, use the [character story](docs/CHARACTER.md) and [artwork and export instructions](docs/WEBSITE.md#artwork); keep instructions technically clear and the mascot recognizable.

For usage questions, try [Discussions Q&A](https://github.com/Muneer320/klicky/discussions/categories/q-a). Use [Ideas](https://github.com/Muneer320/klicky/discussions/categories/ideas) to discuss a proposal before turning it into an implementation issue. The [wiki](https://github.com/Muneer320/klicky/wiki) links to the maintained platform guides.

Please follow our [Code of Conduct](CODE_OF_CONDUCT.md) in issues, pull requests, Discussions and other project spaces. It includes a private contact for reporting concerns.

## Before starting

### Assignment and implementation ownership

Check existing issues, claims, assignments and pull requests before
starting work. Express implementation interest on the relevant issue
and wait for confirmed assignment.

Each issue has one implementation owner unless a maintainer explicitly
approves coordinated work. Do not open a competing implementation PR;
ask the maintainer for a separate task or coordinated scope. Prefer separate
child issues when work can be implemented independently.

A non-owner issue creator who expresses implementation interest has
first right to assignment. Contact that contributor before proposing
reassignment and agree on any handoff with the maintainer.

### Choosing an issue form

Use the appropriate form when opening an issue:

- Bug report: unexpected behavior or regressions.
- Feature request: user problems and proposed improvements.
- Engineering task: scoped implementation, testing or maintenance.
- Documentation improvement: missing, outdated or incorrect guidance.

Use Discussions for setup questions and early ideas. Report security
vulnerabilities privately through Security advisories.

Follow the canonical templates even when submitting through a CLI or
API. Provide verified information and mark unknown or inapplicable
details explicitly.

Before implementing any change, including a small fix, documentation update or
test, find the issue that covers it. Reuse the existing issue when the scope
matches. If none does, open a focused issue first. Follow the issue's claim and
assignment instructions, coordinate planned or reserved work there, and link the
issue in your pull request.

All repository changes must be developed on a feature branch and submitted through a pull request to `master`. Do not commit directly to `master`; wait for the relevant CI and validation checks to pass before merging. The generated-avatar job below is a narrowly scoped automation exception, still subject to branch protection.

## Contributor credit

For your first contribution, append your name or GitHub handle, profile link and a short contribution summary to the table in [CONTRIBUTORS.md](CONTRIBUTORS.md). You can include this in the same PR as your work; the credit ships when the PR merges. Copy an existing row and replace the handle in its profile and history links. Keep one row per person and leave existing entries in place.

The required contributor policy check fails if your GitHub account is missing from the proposed contributor table. Add your entry in the same PR; existing contributors pass without a reminder. GitHub bots are exempt. If you prefer not to be listed, ask a maintainer for the `contributor-credit-exempt` PR label.

For later contributions, expand your existing summary only when you contribute in a new area or need to correct it. Use the existing full merged-PR and commit-history links instead of listing every PR manually. For completed work outside Git, such as testing, design or sound recordings, link the relevant issue, discussion or artifact so the credit can be reviewed too.

Only maintain your entry in CONTRIBUTORS.md. After maintainers complete the linked setup, the dedicated avatar workflow updates the README and website portraits automatically after merge; do not regenerate or edit those sections in your PR. Written credits without a GitHub profile remain welcome. Maintainers can find setup and recovery details in [Contributor-avatar automation](docs/CONTRIBUTOR_AVATARS.md).

Please keep credits factual and limited to the work being contributed. You can request a correction or removal through a documentation PR or Discussion. Maintainers review credits alongside the rest of the contribution.

## Contribution board

The pinned [contributor tracker](https://github.com/Muneer320/klicky/issues/396)
lists open tasks, descriptions, labels, assignments and pull requests. Its generated
section refreshes on issue and PR changes and roughly twice daily. Discussion
and claims stay on each issue.

Use the [contribution board](https://github.com/users/Muneer320/projects/1) to
find available work and check its current status. Keep discussion on the original
issue or pull request and link related work to avoid duplicates. Submit pull
requests to this repository using the workflow above.

## Development setup

Use the README's build prerequisites for [Linux](docs/INSTALLATION.md#linux-from-source), [macOS](docs/INSTALLATION.md#macos) or the [Windows guide](docs/WINDOWS.md). Install Rust 1.87 or newer; distribution-provided Rust packages may be older. Windows uses the MSVC toolchain and Windows SDK resource compiler. Building and running the automated tests does not require installing a login service or granting keyboard access.

Clone the repository, then run the [checks below](#tests):

```bash
git clone https://github.com/Muneer320/klicky.git
cd klicky
```

For local Python tooling, use a repository-root `.venv/`. Git ignores that path and the documentation checker skips it; other repository directories remain checked.

For repeatable user-path evidence, use the project-local
[Klicky verification skill](.agents/skills/verify-klicky/SKILL.md). It includes an
isolated Windows pack-validation journey and a feature map for desktop controls,
with separate ownership and hardware preconditions.

## macOS package builds

Package builds on macOS may set `KLICKY_MACOS_INSTALL_BINARY` **at compile time**
to a fixed, absolute launcher path in their managed prefix. That launcher must be
a regular executable; its parent directories may include a package manager's
stable symlink. Source installs keep the existing `~/.local/bin/klicky` checks.
The launcher should set `KLICKY_SYSTEM_SOUNDS_DIR` for bundled sounds. The menu
helper accepts `KLICKY_MENU_CLI` and `KLICKY_MENU_ICON` from its launcher to locate
the matching CLI and template image. Package lifecycle tests must cover those
paths after upgrades and must preserve the user's configuration on removal.

## Repository map

| Path         | Purpose                                                                     |
| ------------ | --------------------------------------------------------------------------- |
| `src/`       | See the complete [architecture module map](docs/ARCHITECTURE.md#module-map) |
| `tests/`     | CLI lifecycle and status regression tests                                   |
| `packaging/` | Distribution metadata, service units, desktop helpers, and Pages template   |
| `scripts/`   | Installation, removal, APT publication, and validation tools                |
| `sounds/`    | Bundled sound packs                                                         |
| `docs/`      | Architecture and platform documentation                                     |

## Engineering guidelines

- Understand the current path before replacing it.
- Prefer the smallest correct design.
- Keep platform details in their adapters. Preserve the existing Unix engine and the Windows coordinator boundaries.
- Keep decoding, filesystem access, and device creation out of the keypress path.
- Add comments only for non-obvious constraints or platform quirks.
- Do not add abstractions for hypothetical platforms.
- Do not add a dependency when a small standard-library solution is clearer.
- Preserve the original project attribution and license.

## Tests

Write tests for behavior that can regress:

- Key mappings
- Key-down and repeat filtering
- Sound-pack parsing
- Normalization boundaries
- Configuration behavior
- IPC serialization
- Bugs with a deterministic reproduction

Do not add tests for trivial delegation or compiler-enforced properties. Hardware behavior needs a real device test and a written environment description.

Start with the tests that exercise the changed behavior while iterating. Reuse
existing regression coverage where it fits. Shared/core Rust changes use the full
root-crate checks below; an independent helper-only change uses that helper's
manifest and CI job instead of rebuilding the engine unnecessarily:

```bash
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets --all-features -- -D warnings
PYTHONUTF8=1 python3 -B scripts/check-docs.py
```

Clippy includes compilation checks. Run `cargo build --release` when changing
build behavior or preparing a package; package CI also builds release binaries.
For prose-only edits, run the documentation and whitespace checks without Rust
builds/tests/lints. Select local work from the affected behavior; required CI still
applies. A passing check for unchanged relevant inputs does not need another local
run solely for reassurance. Rerun when later edits, a failure or an unresolved
concern affect its result, and report any native platform coverage left to CI.

For website JavaScript or the branding exporter, use Node.js 24+ and run
`npm ci` followed by `npm run lint` from the repository root. This development-only
check uses `@cloudflare/oxlint-config`; it does not add Node to app installation
or runtime. Omarchy's QML JavaScript keeps its separate QML checks.

When a change touches the root, `packaging/linux-tray` or
`tools/windows-qualification` Cargo manifest or lockfile, or `.cargo/audit.toml`,
CI runs `cargo audit --deny warnings` against the RustSec advisory database for
all three lockfiles. It also runs weekly and can be
started manually. To reproduce it, install the pinned tool with
`cargo install cargo-audit --locked --version 0.23.0`, then run
`cargo audit --deny warnings`,
`cargo audit --deny warnings --file tools/windows-qualification/Cargo.lock` and
`cargo audit --deny warnings --file packaging/linux-tray/Cargo.lock --ignore RUSTSEC-2026-0370 --ignore RUSTSEC-2026-0371 --ignore RUSTSEC-2026-0372`.
Only the optional tray allows those three informational maintenance notices:
zvariant, zbus_names and zvariant_derive moved into zbus 6, while the tested
ksni 0.3.x helper still uses zbus 5. I accepted these exact notices;
vulnerabilities and every other warning remain fatal. The root audit has no
additional exceptions.

`scripts/check-docs.py` checks the repository's own Markdown and SVG files. It
has separate regression tests that run the checker against temporary fixtures.
Run them as well when you change `scripts/check-docs.py`, so a fix for one link
form doesn't break another:

```bash
python3 -B -m unittest scripts/test_check_docs.py
PYTHONUTF8=1 python3 -B scripts/check-docs.py
```

[CI](.github/workflows/ci.yml) and [package validation](.github/workflows/packages.yml)
select checks by changed paths; shared build inputs, unknown paths, scheduled
and manual runs retain full coverage. Required gates fail if scope detection
fails. When native checks are not selected, the macOS-named gate runs on Linux
and does not establish native macOS coverage. Release candidates retain exact-source native package checks (including
Intel and Apple Silicon) and Defender scanning. PRs restore caches only;
trusted master pushes populate them.

[CodeQL](.github/workflows/codeql.yml) scans affected languages on PRs and all
five on scheduled/manual runs, including verified Swift extraction.

For APT changes, run `python3 -B -m unittest scripts/test_apt_repository.py` and, on Linux with GnuPG and reprepro, `python3 -B scripts/test_apt_repository_integration.py PACKAGE.deb`. See [APT validation coverage](docs/MAINTAINING_APT.md#validation-coverage) for what these checks establish. For website changes, follow the [website checks](docs/WEBSITE.md#preview-and-validate). In PowerShell, set `$env:PYTHONUTF8 = '1'` before running these Python commands.

### PowerShell documentation check

On Windows, run the repository documentation check from PowerShell:

```powershell
$env:PYTHONUTF8 = '1'
py -3 -B scripts/check-docs.py
```

Use an existing Python 3 installation; the optional root `.venv/` is described in [Development setup](#development-setup).

This command checks documentation only; it does not replace the APT or website checks above.

## macOS menu checks

Run `python3 -B scripts/test-macos-menu.py` on macOS to test the helper's subprocess client and native menu state. Run `cargo test` for playback, JSON status, and CLI regression coverage. These checks do not require installing a login service or granting keyboard access.

For manual validation, record the macOS version, CPU architecture, audio hardware, and installation method:

- Use keyboard navigation and VoiceOver in light and dark appearance. Check labels, submenus, disabled Pause/Resume actions, and pack/volume checkmarks.
- Pause while typing, then resume. Confirm sound stops without changing the daemon PID or replaying old input. Check that mute and pause remain separate.
- Set a non-preset CLI volume such as `0.73`, switch packs from the menu and CLI, and refresh after adding or removing a custom pack. Check the current selections.
- In Audio Output, select a device (including one currently serving as the system default), then Follow System Default. Check policy checkmarks and live availability. Duplicate names must remain independently selectable by stable UID. Reopen the menu after CLI changes or device changes.
- While paused, disconnect/reconnect the selected device and sleep/wake. Check that it stays paused and Retry Audio never resumes it. With an older or failing audio backend, playback/service controls and Quit must remain usable; refresh must not leave controls stuck disabled.
- Try an invalid pack, unavailable CLI, and stalled command. Confirm errors remain visible, the last working pack remains selected, and the menu and Quit stay responsive.
- Toggle login startup while paused. Confirm the PID and pause state stay unchanged. Test service start/stop separately and confirm quitting the menu helper leaves the daemon running.
- Check source/Homebrew CLI and icon overrides, upgrades, and removal. Record Intel and Apple Silicon results separately.

Compilation and automated fixtures do not establish physical keyboard, audio, or VoiceOver behavior. Record those results separately in the PR, along with any checks that remain pending.

## CodeQL maintenance

The [advanced scanning workflow](.github/workflows/codeql.yml) covers Actions,
JavaScript/TypeScript, Python, Rust and the macOS Swift helper. Swift uses the
same direct `swiftc` build as the menu installer, without installing or running
the app. The workflow verifies that `KlickyMenu.swift` is in the extracted source
archive and retains SARIF results as short-lived CI artifacts.

CodeQL uses the advanced workflow. `CODEQL_ADVANCED_ENABLED` controls SARIF uploads; keep a single active upload configuration. GitHub [rejects advanced uploads while default setup is enabled](https://docs.github.com/en/code-security/reference/code-scanning/sarif-files/troubleshoot-sarif-uploads/default-setup-enabled).

## Commits

- Use a feature branch.
- Keep each commit to one logical change.
- Use short, single-line commit subjects.
- Conventional prefixes such as `feat:`, `fix:`, `docs:`, and `perf:` are preferred.
- Do not mix unrelated formatting with behavior changes.
- Do not include generated build output or local configuration.

## Pull requests

### Documentation and verification responsibilities

Review the documentation-impact checklist in the
[PR template](.github/PULL_REQUEST_TEMPLATE.md).

Update affected documentation alongside behavior changes where
practical. Verify examples against the tested revision and distinguish
stable releases from unreleased, source-only or proposed behavior.

An internal refactor without public behavior changes may mark
documentation impact N/A with a reason. Documentation-only changes
require relevant documentation checks, not unrelated Cargo builds.

Contributors must personally understand and review their changes,
write their initial PR descriptions and disclose AI assistance under
the existing [AI contribution policy](https://github.com/Muneer320/klicky/discussions/359).

A good pull request includes:

- The problem and why it matters
- The chosen approach
- Alternatives considered when the change is architectural
- Exact verification commands and results
- Hardware and desktop details for input or audio changes
- Documentation updates for user-visible behavior
- For app or website UI changes, screenshots or a short recording embedded in the PR description showing the changed appearance, flow or state

Use screenshots for static changes and a recording when interaction matters. Include
before/after views where useful, identify the platform or desktop, and keep private
desktop content out of the capture. Label mockups or previews clearly; visual
evidence supplements the relevant checks and does not establish unperformed
platform or hardware qualification.

CI must pass on Windows, Linux and macOS. Compilation on a platform does not count as runtime verification on that platform. Windows artifact workflows create unsigned test packages without release publication. Installer lifecycle changes require installation/upgrade/removal and failure-recovery evidence; input/audio changes require physical measurements or explicit unresolved qualification limits. See the [Windows guide](docs/WINDOWS.md).

## Sound contributions

Only submit recordings you created or have permission to redistribute. Include the source, creator, and license or permission statement in the pull request.

## Style

Public documentation uses direct technical language, minimal emoji, and no em dashes. Prefer short paragraphs and concrete claims backed by code or measurements. Include details the intended reader needs; link to the canonical guide rather than repeating it or explaining unrelated implementation internals.
