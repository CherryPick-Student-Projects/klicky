# Klicky for Waybar

A Waybar custom module that shows Klicky's state and controls it. It is one standard-library Python 3 script, [`klicky_waybar.py`](klicky_waybar.py).

| Waybar action | What it does |
| --- | --- |
| Module text | `Klicky 80%` running, `Klicky paused`, `Klicky off` stopped, `Klicky ...` starting or not answering, `Klicky ?` status unavailable |
| Click | Pause a running engine, or resume a paused one |
| Scroll up / down | Raise or lower the volume by 5 points, clamped to 0 to 100% |
| Tooltip | State, sound pack and volume |

The module never starts or stops the engine. Click and scroll do nothing, and exit with status 1, unless a fresh `klicky status --json` shows a responsive running engine. Scrolling while paused changes the volume and keeps playback paused. Overlapping clicks and scrolls run one at a time, so fast scrolling does not lose steps. After each change the script reads the status again and reports an error if the change did not take effect.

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
  "on-click": "$HOME/.config/waybar/klicky_waybar.py toggle",
  "on-scroll-up": "$HOME/.config/waybar/klicky_waybar.py up",
  "on-scroll-down": "$HOME/.config/waybar/klicky_waybar.py down"
}
```

Waybar re-runs `exec` after a click or scroll command finishes, so the text updates at once instead of waiting for the interval.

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

## Start the engine

The module is a display and a pair of controls, not a launcher. When it shows `Klicky off`, start Klicky yourself, for example with `klicky service start`.

## Testing

`python3 -B -m unittest scripts/test_waybar_module.py` runs the script against a fake `klicky` that returns scripted status and records every call. The tests cover each state, malformed or unsupported status output, timeouts, the rule that refreshing only reads status, and the click and scroll rules above.

These tests use controlled CLI responses only. The module has not been run inside a live Waybar session, so check the bar, click and scroll behavior on your own setup.
