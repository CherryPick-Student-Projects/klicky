# Sound packs

Users validate custom packs before installing them, discover available sounds and
switch the active pack without losing the previous working settings on failure.

## Sub-features

- `pack-validate`: accept a valid pack; reject malformed/missing input unchanged.
- `pack-discover`: list bundled/custom packs, with user overrides.
- `pack-switch-cli` and `pack-switch-tray`: persist and activate a valid selection.
- `pack-refresh-tray`: discover newly installed custom packs.
- `pack-switch-reject`: keep the last working selection after a rejected change.

## How to get to it (user POV)

- Run `klicky validate-pack DIRECTORY`, `klicky list` or `klicky switch NAME`.
- Open the notification-area Klicky menu, then **Sound pack** or
  **Refresh sound packs**. Custom packs live in the test user's Klicky `sounds`.

## Driving it with verify-pack.ps1 and the public CLI/tray

Preconditions:

- Source build and doctor pass. Offline validation needs no running app.
- Switching/refresh require the owned desktop and disposable user data. Bundled
  `cherrymx-black-abs` and `eg-oreo` must both appear in `& $binary list`.

- **Offline validation.** Run `pwsh -NoProfile -File ./.agents/skills/verify-klicky/scripts/verify-pack.ps1 -Mode VerifyPack -Binary $binary`.
  Require its PASS line, successful valid-path decode, nonzero malformed JSON and
  missing-directory results, unchanged fixture/config hashes and cleanup flags.
  Read the printed `evidence.json`; confirm both evidence files still exist.
- **Discover.** Record `& $binary list` and compare against the supplied `sounds`
  directories. Do not assert an exact count when custom packs exist.
- **CLI switch.** Save the current selection from `& $binary status`, run
  `& $binary switch eg-oreo`, then `& $binary status`. Require success and
  `Sound pack: eg-oreo`, with volume and Pause preserved. Check the test user's
  `config.toml` contains `sound_pack = "eg-oreo"`; restart the owned app paused
  and confirm it loads that pack before claiming persistence across restart.
- **Tray switch.** Choose **Sound pack > cherrymx-black-abs**, reopen the menu
  and capture its checkmark plus `& $binary status` and saved configuration.
- **Refresh.** Copy the bundled `eg-oreo` folder to the disposable custom-sounds
  directory as `verification-pack`. Choose **Refresh sound packs**, reopen
  **Sound pack** and require `verification-pack`. Select it and verify status;
  restore a bundled selection before removing only that fixture directory.
- **Reject.** Run `& $binary switch verification-pack-does-not-exist`. Require
  a nonzero exit and unchanged selected pack, volume and config after readback.

## Gotchas

- Released v0.8.0 lacks `validate-pack`; use the source-built console EXE.
- The offline proof uses the real decoder but cannot establish audible quality,
  live switching, discovery or tray refresh. Report their coverage separately.
- Changing profile environment variables does not isolate Windows Known Folders.
- A save timeout has an uncertain outcome; read live and persisted state before
  retrying. Do not infer success or change the journey to skip a missing pack.
