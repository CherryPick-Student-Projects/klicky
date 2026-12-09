# Klicky for i3blocks

An i3blocks block that shows Klicky's state and controls it. It is one standard-library Python 3 script, [`klicky_i3blocks.py`](klicky_i3blocks.py).

For changes to the embedded client, follow the [shared bar client guide](../BAR_CLIENT.md).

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

## Optional update block

The update block requires Klicky 0.7.0 or later. Add it alongside the playback block or use it on its own:

```ini
[klicky-update]
command=KLICKY_UPDATE_TERMINAL='foot --hold' "$HOME/.config/i3blocks/klicky_i3blocks.py" updates
interval=1
```

Left-click to run `klicky update --check` in the background. The block shows when the check is running, whether your build is current or a newer GitHub release exists, or whether the check failed. The one-second interval refreshes the display from local state. A check only starts on a click, and clicks during a check are ignored.

A newer GitHub release may reach your package manager later. For APT and pacman installs, check your package source for availability.

Right-click opens the normal `klicky update` confirmation in your terminal. The example uses Foot on Wayland. On X11 you can use `KLICKY_UPDATE_TERMINAL='xterm -hold -e'`. Set the terminal command and any arguments needed to keep the window open and run a program. Omit `KLICKY_UPDATE_TERMINAL` if you only want to check for updates.

## Remove

Delete the `[klicky]` and `[klicky-update]` blocks you added to your i3blocks configuration, then delete `~/.config/i3blocks/klicky_i3blocks.py`.

## Start the engine

The block is a display and a pair of controls, not a launcher. When it shows `Klicky off`, start Klicky yourself, for example with `klicky service start`.

## Testing

`python3 -B -m unittest scripts/test_i3blocks_module.py` runs the script against a fake `klicky` that returns scripted status and records every call. The tests cover playback state and controls, update results and timeouts, both click variables, overlapping actions, and the terminal requirement for updates.

The tests use controlled CLI responses. Check the playback controls and terminal command on your desktop after adding the blocks.
