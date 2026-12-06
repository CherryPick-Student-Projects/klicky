# Shared bar client

Waybar, i3blocks and Polybar remain standalone standard-library Python scripts.
Copying an adapter still requires only its existing script; no shared runtime
module or Python package installation is needed.

Edit shared subprocess, status validation, locking and update-summary handling in
[`bar_client.py`](bar_client.py), then regenerate the marked client blocks:

```sh
python3 -B scripts/sync-bar-clients.py
python3 -B scripts/sync-bar-clients.py --check
```

Run those commands from the repository root. CI rejects stale generated blocks.
Keep rendering and bar-specific event handling outside the marked blocks. The
generator embeds the common client in all three scripts and the click/volume
helpers in Waybar and i3blocks. Lock names and each bar's wait policy remain
adapter-specific.

Status validation rejects contradictory running/process/paused state before any
control action. The existing schema and update-summary format are unchanged.
Use the three adapter suites listed in their guides to check deployed script
behavior; generation checks alone do not exercise a desktop or a live engine.
