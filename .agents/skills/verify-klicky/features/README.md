# Klicky verification map

Read [the skill](../SKILL.md) for launch, ownership, evidence and cleanup. This
seed covers five core Windows features; update/install flows, website and other
platform helpers remain separate scopes, not implicitly verified.

## Baseline preconditions

- Windows 11 x64, PowerShell 7, a successful source build and passing doctor.
- `$binary` is the absolute source-built console EXE. The helper resolves fixtures
  from the checkout and starts every pack journey in fresh scratch state.
- Offline pack validation is independent of any desktop instance. No profile
  environment-variable override is used as isolation.
- All other journeys require the skill's agreed disposable desktop session, fresh
  data and the retained owned process. `$evidence` is outside tracked source.
- Native UI actions use accessible menu names, not coordinates. If native driving
  is unavailable, record that entry point as blocked and retain CLI-only evidence.

## Driving conventions

- The harness is `verify-pack.ps1` for offline proof; desktop recipes use the
  public CLI and native tray menu. Commands below assume PowerShell.
- Log every command/action and result. CLI success needs a second status view;
  persistent changes also need a config readback and restart check where stated.
- Start each desktop journey paused. Restore pack, volume and output preferences
  before stopping; remove disposable data only within the agreed test scope.
- Never operate an existing personal instance, register login startup or capture
  microphone audio merely because the offline smoke test was requested.

## Proof and failure reporting

Record sub-feature ID and entry point. Capture CLI arguments, stdout, stderr and
exit code; tray actions need before/action/after screenshots or a recording and
CLI state readback. Capture actual observable side effects. A missing output
device, absent input permission or unavailable tray tool is an unmet precondition,
not a passed substitute path. A timeout is an unknown result until doctor resolves
the state. Keep failures and evidence after cleanup. Physical sound/input claims
need controlled hardware observations; aggregate counters alone cannot prove them.

## Features

| Feature | Entry points and proof |
|---|---|
| [Sound packs](sound-packs.md) | Offline validation, CLI discovery/switch, tray Sound pack and refresh |
| [Playback session](playback.md) | CLI start/pause/resume/stop, tray Pause/Resume/Quit |
| [Volume and mute](volume.md) | CLI volume, tray Volume, persisted selection and independent Pause |
| [Audio output](audio-output.md) | CLI audio commands, tray Audio output and Retry audio |
| [Login startup](startup.md) | CLI service controls, tray Start with Windows and session ownership |

Completing one sub-feature proves only its exercised entry point. A feature-wide
claim requires all mapped entries for that feature or explicit unverified entries.
