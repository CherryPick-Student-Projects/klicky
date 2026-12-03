# Klicky for i3blocks

An i3blocks block that shows Klicky's state and controls it. It is one standard-library Python 3 script, [`klicky_i3blocks.py`](klicky_i3blocks.py).

| Block | Meaning |
| --- | --- |
| `Klicky 80%` | Running, at 80% volume |
| `Klicky paused` | Running but manually paused (yellow) |
| `Klicky off` | Stopped (grey) |
| `Klicky ...` | Starting or not answering (grey) |
| `Klicky ?` | Status unavailable: missing command, timeout, bad or unsupported output (red) |

| Action | What it does |
| --- | --- |
| Left click | Pause a running engine, or resume a paused one |
| Wheel up / down | Raise or lower the volume by 5 points, clamped to 0 to 100% |

The block never starts or stops the engine. Click and wheel do nothing, and report why on stderr, unless a fresh `klicky status --json` shows a responsive running engine. Wheel changes keep playback paused. After each change the script reads the status again and reports an error if the change did not take effect. If the engine exits between the status read and a volume change, the Klicky CLI saves the new volume for the next start instead of failing, so a volume change is not guaranteed to leave your settings untouched when the engine stops at that moment. Overlapping clicks and wheel steps run one at a time.

The block prints only fixed text, never the sound pack name or other CLI output, so there is nothing to escape whether or not you set `markup=pango`.

## Requirements

- i3blocks. Clicks are handled for i3blocks 1.5 (which sets `button`) and for older versions (which set `BLOCK_BUTTON`).
- Python 3.
- Klicky 0.6.0 or later, with `klicky status --json` (schema 1), `pause`, `resume` and `volume` on your `PATH`. Set `KLICKY_BIN` in the block command if `klicky` is not on the `PATH` i3blocks starts with.

## Install

```sh
install -Dm755 klicky_i3blocks.py ~/.config/i3blocks/klicky_i3blocks.py
```

Add this block to your i3blocks configuration, in the position you want it:

```ini
[klicky]
command=$HOME/.config/i3blocks/klicky_i3blocks.py
interval=10
```

Reload i3blocks. A click re-runs the block, so the text updates at once instead of waiting for the interval.

If i3blocks cannot find Klicky on its PATH, replace the command line with the following, using the absolute path to your Klicky executable. This also works on i3blocks 1.4.

```ini
command=KLICKY_BIN="/path/to/klicky" "$HOME/.config/i3blocks/klicky_i3blocks.py"
```

If your i3bar sends wheel events as buttons 4 and 5 (the default), no extra configuration is needed.

## Remove

Delete the `[klicky]` block from your i3blocks configuration and delete `~/.config/i3blocks/klicky_i3blocks.py`. Klicky itself and its settings are untouched.

## Start the engine

The block is a display and a pair of controls, not a launcher. When it shows `Klicky off`, start Klicky yourself, for example with `klicky service start`.

## Testing

`python3 -B -m unittest scripts/test_i3blocks_module.py` runs the script against a fake `klicky` that returns scripted status and records every call. The tests cover each state, malformed or unsupported status output, timeouts, the rule that a refresh only reads status, both click variables, the wheel and clamping rules, and overlapping actions.

These tests use controlled CLI responses only. The block has not been run inside a live i3blocks session, so check clicks, the wheel and engine restart on your own setup.
