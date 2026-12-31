#!/bin/sh
# Local evidence for docs/LINUX_TRAY.md. No settings or startup changes.
set -eu
export LC_ALL=C
desktop=${XDG_CURRENT_DESKTOP:-}
session=${XDG_SESSION_TYPE:-}
case ":$desktop:" in
    *:GNOME:*) ;;
    *) echo 'Run inside the GNOME desktop being tested.' >&2; exit 1 ;;
esac
case "$session" in
    wayland|x11) ;;
    *) echo 'Expected a Wayland or X11 session.' >&2; exit 1 ;;
esac
for tool in gdbus gnome-extensions; do
    command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }
done
version=$(gdbus call --session --timeout 5 --dest org.gnome.Shell \
    --object-path /org/gnome/Shell --method org.freedesktop.DBus.Properties.Get \
    org.gnome.Shell ShellVersion) || exit 1
printf 'Running GNOME Shell %s (%s)\n' "$version" "$session"
if [ -r /etc/os-release ]; then
    grep '^PRETTY_NAME=' /etc/os-release || true
fi
if [ "$#" -ne 1 ]; then
    echo 'Choose the tray extension UUID from gnome-extensions list and pass it as the only argument.' >&2
    exit 2
fi
case "$1" in
    ''|-*|*[!a-zA-Z0-9._@+-]*) echo 'Invalid extension UUID' >&2; exit 2 ;;
esac
info=$(gnome-extensions info "$1") || exit 1
printf 'Extension %s\n' "$1"
printf '%s\n' "$info" | grep -E '^[[:space:]]*(Name|Version|State|Enabled):' || true
watcher=$(gdbus call --session --timeout 5 --dest org.freedesktop.DBus \
    --object-path /org/freedesktop/DBus --method org.freedesktop.DBus.NameHasOwner \
    org.kde.StatusNotifierWatcher) || exit 1
printf 'StatusNotifierWatcher has an owner %s\n' "$watcher"
cat <<'CHECKS'
Unverified. Record observations using docs/LINUX_TRAY.md before claiming compatibility.
[ ] Extension source, supported Shell versions and Klicky helper build
[ ] Icon visibility and engine status checked separately
[ ] Playback, Pause/Resume, volume, packs and live menu state
[ ] Keyboard navigation and focus in light and dark themes
[ ] Engine login preference independent of helper autostart
[ ] Icon and menu recovery after session restart
[ ] Helper removal preserves engine, settings and unrelated entries
CHECKS
