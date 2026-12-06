# Audio output and recovery

Users route only Klicky's audio to a selected output or follow the system default.
Unavailable-device recovery must preserve manual Pause and the saved selection.

## Sub-features

- `audio-observe`: list outputs and distinguish requested from confirmed active.
- `audio-select-cli` and `audio-select-tray`: choose a stable WASAPI endpoint.
- `audio-default-cli` and `audio-default-tray`: restore following system default.
- `audio-retry-cli` and `audio-retry-tray`: recover without resuming Pause.

## How to get to it (user POV)

- Run `klicky audio outputs`, `audio status`, `audio select --backend wasapi --id ID`,
  `audio follow-default`, `audio retry` or Windows `retry-audio`.
- Open **Audio output** for device names, **Follow system default** and
  **Refresh outputs**; **Retry audio** is in the main tray menu.

## Driving it with the public CLI/tray

Preconditions:

- Owned paused desktop and agreed output-device scope. Record the original
  requested policy. At least one enumerated available endpoint is required;
  disappearance/reconnection needs an agreed removable output and physical action.

- **Observe.** Capture `& $binary audio outputs` and `& $binary audio status`.
  Parse JSON and select an actual device ID, not a display name or list index:
  `$outputs = (& $binary audio outputs | Out-String | ConvertFrom-Json)`;
  `$endpointId = $outputs.devices[0].id`. Stop if the list is empty.
- **CLI select.** Run `& $binary audio select --backend wasapi --id $endpointId`.
  Poll `audio status` with a 15-second deadline. Require requested mode `device`,
  matching ID/backend, availability `available` and matching `active.id`.
  Inspect the saved output policy; keep Pause, volume and pack unchanged.
- **Tray select/refresh.** Open **Audio output**, choose **Refresh outputs**,
  reopen and select the matching device label. Capture its checkmark and the
  `audio status` result. Duplicate labels have display numbers; correlate them
  with stable endpoint IDs rather than treating those numbers as IDs.
- **Default.** Run `& $binary audio follow-default`; require requested mode
  `system_default`, settled available output and saved policy. Repeat through
  **Audio output > Follow system default** with menu and CLI evidence.
- **Retry.** While paused run `& $binary audio retry`, then separately
  `& $binary retry-audio`; repeat with tray **Retry audio**. After each, poll
  for settled audio state and require `manual_paused: true`, same PID/pack/volume
  and unchanged requested policy. A request acknowledgement alone is insufficient.
- **Physical recovery.** With an explicit removable endpoint selected and paused,
  disconnect/reconnect it. Require silence while unavailable, no fallback and
  return to the same active ID while still manually paused. Capture state during
  both transitions. Restore the original requested policy before cleanup.

## Gotchas

- Device IDs are opaque and case-sensitive; enumerate each run, never hard-code
  a machine ID. Missing hardware is a failed precondition, not simulated recovery.
- Requested/saved policy can update before audio becomes available. Unknown,
  recovering or unavailable is not confirmed physical routing.
- A backend stream/counter cannot establish physical-to-audible latency. Use the
  separate qualification guide only under its agreed hardware/recording scope.
