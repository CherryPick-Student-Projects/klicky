# Klicky for Polybar

This optional `custom/script` module displays Klicky's state. A left click pauses or resumes a responsive engine. The module never starts or stops Klicky. Scrolling does not change volume.

For changes to the embedded client, follow the [shared bar client guide](../BAR_CLIENT.md).

| Label | Meaning |
| --- | --- |
| `Klicky running` | The engine is responding and manual Pause is off. |
| `Klicky paused` | The engine is responding and manually paused. |
| `Klicky off` | Klicky's status confirms the engine is stopped. |
| `Klicky starting` | The process exists and has not answered yet. |
| `Klicky unavailable` | The CLI could not return a supported status. |

## Setup

You need Polybar, Python 3 with its standard library, and Klicky on `PATH`. Use a build with [schema 1 status and Pause/Resume](../../docs/CLI.md#linuxmacos-helper-controls), such as v0.7.0 or newer.

From the Klicky repository, save the script alongside your Polybar configuration:

```sh
install -Dm644 packaging/polybar/klicky_polybar.py "$HOME/.config/polybar/klicky_polybar.py"
```

Add this module to your existing Polybar config and append `klicky` to one of your bar's `modules-left`, `modules-center` or `modules-right` lists:

```ini
[module/klicky]
type = custom/script
exec = python3 "$HOME/.config/polybar/klicky_polybar.py"
interval = 5
click-left = python3 "$HOME/.config/polybar/klicky_polybar.py" toggle
```

Reload the bar as usual. If Klicky is outside Polybar's `PATH`, set `KLICKY_BIN` to its full executable path in the environment that launches Polybar.

The display updates at the next poll after a click. Each poll runs one status request with a five-second timeout. A click reads fresh status, sends one Pause or Resume command and checks the result. A click issued while another click is being handled is ignored. The toggle command reports failures on stderr. The display uses only the fixed labels above.

## Optional update controls

Add `klicky-update` to one of your bar's module lists to show a separate update label. The example uses `xterm` for the optional right-click action. If you use another terminal, adjust that command for its argument syntax or omit the `click-right` line.

```ini
[module/klicky-update]
type = custom/script
exec = exec python3 "$HOME/.config/polybar/klicky_polybar.py" updates
tail = true
format-padding = 1
click-left = kill -USR1 %pid%
click-right = xterm -hold -e python3 "$HOME/.config/polybar/klicky_polybar.py" update
```

Keep the leading `exec` so Polybar's `%pid%` points to the Python process.

Left-click to run `klicky update --check`. The label shows checking, then the result. Clicks during a check are ignored. A newer GitHub release can appear before your package manager offers it. The label includes the installed version and the relevant channel guidance. The check has a 25-second deadline and does not run on startup or during playback polling.

Right-click to show the full `klicky update` report and follow the CLI's confirmation prompt if it offers an update. The adapter uses the existing [installation-specific handoff](../../docs/INSTALLATION.md#centralized-update-command).

## Removal

Remove `klicky` and `klicky-update` from your bar's module lists and remove their config sections. Delete the copied script and reload the bar. Klicky can keep running independently.
