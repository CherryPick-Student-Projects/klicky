# Volume and mute

Users set a persisted playback level or mute with zero while keeping Pause,
engine ownership and login startup independent.

## Sub-features

- `volume-cli`: accept a finite 0.0 to 1.0 level and persist it.
- `volume-tray`: select a 10-percent preset and show its checkmark.
- `volume-mute`: zero keeps the process and playback policy alive but silent.
- `volume-reject`: reject out-of-range input without replacing saved settings.

## How to get to it (user POV)

- Run `klicky volume LEVEL`.
- Open Klicky's notification-area menu and choose **Volume > 50%** or **0%**.

## Driving it with the public CLI/tray

Preconditions:

- The skill's owned paused desktop, its original level recorded, and disposable
  config data. Audible mute checks additionally need agreed physical testing.

- **CLI level.** Run `& $binary volume 0.73`, then `& $binary status` and
  `& $binary diagnostics`. Require volume `0.73`, the same PID and Pause state,
  and numeric `volume = 0.73` in the disposable `config.toml`.
- **Tray preset.** Choose **Volume > 50%**, reopen the submenu and capture
  the checkmark. Require `Volume: 0.5` from status and saved numeric value `0.5`.
- **Mute.** Run `& $binary volume 0`, then `& $binary resume`. Require the same
  PID and unpaused state with zero volume. During controlled Space presses there
  must be silence. Repeat through **Volume > 0%** after restoring a nonzero
  level. Pause again and restore the original level.
- **Reject.** Snapshot live and saved volume, run `& $binary volume 1.5`, and
  require nonzero exit plus unchanged live/config readback.
- **Persistence.** Stop only the owned app, relaunch paused and require the
  restored level from status. Retain both process identities and config evidence.

## Gotchas

- `volume` can save offline settings if no app exists. Doctor ownership before
  mutation; an expired run is not a successful live-control test.
- A non-preset value such as 0.73 need not have a tray preset checkmark.
- Do not use textual rounding to infer mute. Inspect numeric state and physical
  output separately, and leave audible behavior unverified without hardware proof.
