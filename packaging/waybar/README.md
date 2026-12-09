# Klicky for Waybar

A Waybar custom module that shows Klicky's state and controls it. It is one standard-library Python 3 script, [`klicky_waybar.py`](klicky_waybar.py).

For changes to the embedded client, follow the [shared bar client guide](../BAR_CLIENT.md).

| Waybar action | What it does |
| --- | --- |
| Module text | `Klicky 80%` running, `Klicky paused`, `Klicky off` stopped, `Klicky ...` starting or not answering, `Klicky ?` status unavailable |
| Click | Pause a running engine, or resume a paused one |
| Scroll up / down | Raise or lower the volume by 5 points, clamped to 0 to 100% |
| Tooltip | State, sound pack and volume |

The module never starts or stops the engine. Click and scroll do nothing, and exit with status 1, unless a fresh `klicky status --json` shows a responsive running engine. Scrolling while paused changes the volume and keeps playback paused. Overlapping clicks and scrolls run one at a time, so fast scrolling does not lose steps. After each change the script reads the status again and reports an error if the change did not take effect.

If the engine exits between the status read and a volume change, the Klicky CLI saves the new volume for the next start instead of failing, and the script then reports that the change was not confirmed. The status check before the change cannot make that atomic, so a volume change is not guaranteed to leave your settings untouched when the engine stops at that moment.

## Requirements

- Waybar with custom modules.
- Python 3.
- Klicky 0.6.0 or later, with `klicky status --json` (schema 1), `pause`, `resume` and `volume` on your `PATH`. Set `KLICKY_BIN` to the full path if `klicky` is not on the `PATH` Waybar starts with.

## Install

Copy the script and make it executable:

```sh
install -Dm755 klicky_waybar.py ~/.config/waybar/klicky_waybar.py
```

Add the module name to `modules-left`, `modules-center` or `modules-right` in `~/.config/waybar/config.jsonc`, then define it:

```jsonc
"custom/klicky": {
  "exec": "$HOME/.config/waybar/klicky_waybar.py",
  "return-type": "json",
  "interval": 10,
  "signal": 8,
  "exec-on-event": false,
  "on-click": "$HOME/.config/waybar/klicky_waybar.py toggle; pkill -RTMIN+8 waybar",
  "on-scroll-up": "$HOME/.config/waybar/klicky_waybar.py up; pkill -RTMIN+8 waybar",
  "on-scroll-down": "$HOME/.config/waybar/klicky_waybar.py down; pkill -RTMIN+8 waybar"
}
```

Waybar does not behave the same across versions when it refreshes a module after a click, so this config does not rely on it. `exec-on-event` is off, and each control command sends Waybar a signal after it returns. The module has `"signal": 8`, so the signal refreshes this module only; any module with a different signal number is left alone. If another module of yours already uses signal 8, pick a free number and change it in all four places. `pkill` signals every running `waybar` process, and the `;` makes the refresh happen even when the control failed, so the module can show the error state.

The script escapes `&`, `<` and `>` itself, so leave Waybar's `escape` option at its default.

Each state sets a CSS class, so you can style it in `~/.config/waybar/style.css`:

```css
#custom-klicky.paused { color: #e5c07b; }
#custom-klicky.stopped,
#custom-klicky.starting { opacity: 0.6; }
#custom-klicky.error { color: #e06c75; }
```

The classes are `running`, `paused`, `stopped`, `starting` and `error`.

## Remove

Delete the `custom/klicky` block and its entry in the module list, then delete `~/.config/waybar/klicky_waybar.py`. Klicky itself and its settings are untouched.

## Optional update controls

The update controls require Klicky 0.7.0 or later. On an older version, upgrade through your original installer or package manager first.

Add `custom/klicky-update` to a module list and add this separate block. The example uses Foot for the right-click terminal. Change the command for your terminal's syntax or omit `on-click-right` to keep only the check.

```jsonc
"custom/klicky-update": {
  "exec": "\"$HOME/.config/waybar/klicky_waybar.py\" updates",
  "return-type": "json",
  "interval": 1,
  "exec-on-event": false,
  "on-click": "\"$HOME/.config/waybar/klicky_waybar.py\" check-update",
  "on-click-right": "foot --hold \"$HOME/.config/waybar/klicky_waybar.py\" update"
}
```

Left-click to check for updates. The label shows the progress and last result, including the installation-channel guidance. Waybar reads the local result once per second. Only an explicit click contacts GitHub. Checks have a 25-second deadline and extra clicks during a check are ignored.

Right-click opens the existing `klicky update` flow in a terminal. The CLI handles confirmation and the [installation-specific handoff](../../docs/INSTALLATION.md#centralized-update-command). A release on GitHub can appear before your package manager offers it.

To remove the update controls, remove their block and module-list entry.

## Start the engine

The module is a display and a pair of controls, not a launcher. When it shows `Klicky off`, start Klicky yourself, for example with `klicky service start`.

## Testing

`python3 -B -m unittest scripts/test_waybar_module.py` runs the script against a fake `klicky` that returns scripted status and records every call. The tests cover each state, malformed or unsupported status output, timeouts, the rule that refreshing only reads status, and the click and scroll rules above.

The same config and script were also run in real Waybar 0.9.24 under a headless sway 1.9 session, with virtual pointer clicks and wheel events and a scripted stand-in for `klicky`. All five states and their CSS, pause and resume by click, both scroll directions and the 0%/100% limits, scrolling while paused, six rapid scrolls, a deliberately slow control (the display updated when it finished, not at the next poll), a click on a stopped or starting engine, tooltip text for a pack name containing markup and control characters, and recovery after an error and after an engine restart behaved as described above. Only the stand-in CLI was used there; the script has not been run against a live Klicky engine under Waybar, and other Waybar versions and compositors were not tried.
