# Klicky for Polybar

This optional `custom/script` module displays Klicky's state. A left click pauses or resumes a responsive engine. The module never starts or stops Klicky. Scrolling does not change volume.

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

## Removal

Remove `klicky` from your bar's module list, remove the `[module/klicky]` section and delete the copied script. Reload the bar. Klicky can keep running independently.
