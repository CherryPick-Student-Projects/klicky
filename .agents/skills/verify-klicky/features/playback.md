# Playback session

Users pause and resume key sounds without stopping the app, then quit with confirmed
process exit. Pausing is temporary and distinct from mute and login startup.

## Sub-features

- `playback-launch`: launch a bounded foreground session paused.
- `playback-cli` and `playback-tray`: Pause/Resume without replacing the process.
- `playback-input`: controlled presses sound once, with no replay after Resume.
- `playback-stop-cli` and `playback-quit-tray`: confirmed owned-process exit.

## How to get to it (user POV)

- Run `klicky start --paused --seconds 300`, `pause`, `resume` or `stop`.
- In Klicky's notification-area menu choose **Pause**, **Resume** or **Quit**.
- The normal desktop entry is `klicky-desktop.exe --paused`; source verification
  uses console `start` for retained logs. Launcher-entry coverage is separate.

## Driving it with the public CLI/tray

Preconditions:

- The skill's owned, paused desktop has usable input/audio and a saved identity.
- Controlled physical keyboard/audio testing is included in the agreed scope.

- **Launch.** Follow the bounded launch in the skill. Capture diagnostics and
  `& $binary audio status`; require the owned PID, `Paused`, initialized output
  and `manual_paused: true` before proceeding.
- **CLI Resume/Pause.** Run `& $binary resume`, then `& $binary status` and
  `& $binary diagnostics`. Require `Ready`, unchanged PID/pack/volume and
  `manual_paused: false` in `audio status`. Run `& $binary pause`; require
  `Paused` and the same PID. Capture each action and result.
- **Tray alternatives.** Choose **Resume**, then **Pause**; after each action
  capture menu state and CLI readback. Disabled counterparts must match state.
- **Controlled feedback.** Resume; press/release Space, then hold it briefly.
  Require one sound per press and repeat suppression. Pause and press Space,
  then Resume; require silence while paused and no queued sounds on Resume.
  Diagnostics before/after document aggregate behavior, not audible proof.
- **CLI stop.** After ownership doctor, run `& $binary stop`, wait for the
  retained process to exit and require the confirmation plus a subsequent
  `status` reporting `Klicky is not running`.
- **Tray Quit.** Launch a fresh owned bounded session and choose **Quit**.
  Confirm the saved process exited and the tray disappeared. Do not use a
  different instance's disappearance as proof.

## Gotchas

- `Ready` alone cannot prove sound reached a physical output. An unavailable
  endpoint/input source fails the feedback precondition; do not skip those presses.
- `--seconds` auto-exit can invalidate a long run; never silently adopt a new PID.
- A zero volume is mute, not Pause. Pause resets on restart.
- Do not invoke the qualification recorder without explicit recording scope; see
  [the measurement tool](../../../../tools/windows-qualification/USAGE.md).
