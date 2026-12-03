#!/usr/bin/env python3
"""Waybar custom module for Klicky. Standard library only.

    klicky_waybar.py          print one JSON status line for Waybar
    klicky_waybar.py toggle   pause or resume a confirmed, responsive engine
    klicky_waybar.py up       raise the volume by 0.05
    klicky_waybar.py down     lower the volume by 0.05

It talks to the engine only through `klicky status --json`, `pause`, `resume` and
`volume`. It never starts the engine. Set KLICKY_BIN to use a klicky that is not on PATH.
"""
from __future__ import annotations

import contextlib
import html
import json
import os
import queue
import re
import stat
import subprocess
import sys
import tempfile
import threading
import time

try:
    import fcntl
except ImportError:  # Waybar is Linux-only; this keeps the tests runnable elsewhere
    fcntl = None
    import msvcrt

TIMEOUT = 5  # seconds per CLI call; the engine's own request deadline is 3 s
MAX_OUTPUT = 64 * 1024
STEP = 0.05
UPDATE_TIMEOUT = 25
UPDATE_CACHE_WAIT = 5
UPDATE_CHECK_LOCK = "klicky-waybar-update-check.lock"
UPDATE_STATUS_FILE = "klicky-waybar-update.lock"


class Unavailable(Exception):
    """The CLI could not be run, or its answer cannot be trusted."""


class Busy(Unavailable):
    """Another invocation holds the lock."""


class Status:
    def __init__(self, running, process_exists, paused, volume, sound_pack):
        self.running = running
        self.starting = process_exists and not running
        self.paused = paused
        self.volume = volume
        self.sound_pack = sound_pack

    @property
    def state(self):
        if self.running:
            return "paused" if self.paused else "running"
        return "starting" if self.starting else "stopped"


def _read_output(pipe, output):
    try:
        with pipe:
            captured = pipe.read(MAX_OUTPUT + 1)
        output.put(captured)
    except OSError as error:
        output.put(error)


def run(klicky, args, timeout=TIMEOUT):
    deadline = time.monotonic() + timeout
    try:
        child = subprocess.Popen(
            [*klicky, *args],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
    except OSError:
        raise Unavailable("klicky could not be run") from None
    output = queue.Queue(maxsize=1)
    # A reader thread supports the same bounded pipe read on Linux and Windows.
    reader = threading.Thread(target=_read_output, args=(child.stdout, output), daemon=True)
    try:
        reader.start()
        captured = output.get(timeout=max(0, deadline - time.monotonic()))
        if isinstance(captured, OSError):
            raise Unavailable("klicky output could not be read")
        if len(captured) > MAX_OUTPUT:
            raise Unavailable("klicky printed too much")
        code = child.wait(timeout=max(0, deadline - time.monotonic()))
        if code != 0:
            raise Unavailable(f"klicky exited with status {code}")
        return captured
    except (queue.Empty, subprocess.TimeoutExpired):
        raise Unavailable("klicky did not answer in time") from None
    finally:
        if child.poll() is None:
            child.kill()
            child.wait()


def _reject_constant(name):
    raise ValueError(name)


def read_status(klicky, timeout=TIMEOUT):
    raw = run(klicky, ["status", "--json"], timeout)
    try:
        data = json.loads(raw.decode("utf-8"), parse_constant=_reject_constant)
    except ValueError:
        raise Unavailable("klicky printed invalid JSON") from None
    if not isinstance(data, dict):
        raise Unavailable("klicky printed unexpected JSON")
    version = data.get("schema_version")
    if type(version) is not int or version != 1:
        raise Unavailable("unsupported status schema; update Klicky")
    for key in ("running", "process_exists", "paused"):
        if type(data.get(key)) is not bool:
            raise Unavailable("unsupported status schema; update Klicky")
    volume = data.get("volume")
    if type(volume) not in (int, float) or not 0 <= volume <= 1:
        raise Unavailable("klicky reported an invalid volume")
    pack = data.get("sound_pack")
    if not isinstance(pack, str):
        raise Unavailable("unsupported status schema; update Klicky")
    return Status(data["running"], data["process_exists"], data["paused"], volume, pack)


def _clean(text, limit=64):
    text = "".join(ch if ch.isprintable() else " " for ch in text)
    return html.escape(text[:limit], quote=False)


def render(klicky, timeout=TIMEOUT):
    try:
        status = read_status(klicky, timeout)
    except Unavailable as error:
        return {
            "text": "Klicky ?",
            "alt": "error",
            "class": "error",
            "tooltip": _clean(f"Klicky status unavailable: {error}", 200),
        }
    percent = round(status.volume * 100)
    text = {
        "running": f"Klicky {percent}%",
        "paused": "Klicky paused",
        "stopped": "Klicky off",
        "starting": "Klicky ...",
    }[status.state]
    detail = {
        "running": "Running",
        "paused": "Paused (resume with a click)",
        "stopped": "Stopped (start it with klicky service start)",
        "starting": "Starting or not answering; wait before changing it",
    }[status.state]
    lines = [detail, f"Sound pack: {_clean(status.sound_pack)}", f"Volume: {percent}%"]
    return {
        "text": text,
        "alt": status.state,
        "class": status.state,
        "percentage": percent,
        "tooltip": "\r".join(lines),
    }


def _open_control_lock(name):
    if not fcntl:
        # Windows is only used to run the adapter tests.
        directory = os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir()
        return open(os.path.join(directory, name), "a+b")

    uid = os.geteuid()
    directory = os.environ.get("XDG_RUNTIME_DIR")
    if not directory:
        # Use the account's home, never a name another user can claim in /tmp.
        directory = os.path.join(os.path.expanduser("~"), ".klicky-controls")
        if not os.path.isabs(directory):
            raise OSError("no home directory for the control lock")
        try:
            os.mkdir(directory, 0o700)
        except FileExistsError:
            pass

    directory_fd = os.open(directory, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        info = os.fstat(directory_fd)
        if info.st_uid != uid or info.st_mode & 0o077:
            raise OSError("control lock directory is not private")
        flags = os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK
        lock_fd = os.open(name, flags, 0o600, dir_fd=directory_fd)
    finally:
        os.close(directory_fd)
    try:
        info = os.fstat(lock_fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != uid or info.st_mode & 0o077:
            raise OSError("control lock file is not private")
        return os.fdopen(lock_fd, "r+b")
    except Exception:
        os.close(lock_fd)
        raise


@contextlib.contextmanager
def _locked(wait, name="klicky-waybar.lock", shared=False):
    """Serialize controls and let concurrent update polls share read access."""
    try:
        handle = _open_control_lock(name)
    except OSError:
        raise Unavailable("could not open the control lock") from None
    try:
        deadline = time.monotonic() + wait
        while True:
            try:
                if fcntl:
                    mode = fcntl.LOCK_SH if shared else fcntl.LOCK_EX
                    fcntl.flock(handle, mode | fcntl.LOCK_NB)
                else:
                    handle.seek(0)
                    msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
                break
            except OSError:
                if time.monotonic() >= deadline:
                    raise Busy("another Klicky action is still running") from None
                time.sleep(0.02)
        try:
            yield handle
        finally:
            if not fcntl:
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
    finally:
        handle.close()


def _act(klicky, decide, timeout=TIMEOUT):
    """Re-read the state, run one command, then confirm it took effect."""
    try:
        with _locked(timeout * 4):
            return _act_locked(klicky, decide, timeout)
    except Unavailable as error:
        print(f"klicky-waybar: {error}", file=sys.stderr)
        return 1


def _act_locked(klicky, decide, timeout):
    try:
        before = read_status(klicky, timeout)
        if not before.running:
            print(f"klicky-waybar: engine is {before.state}; nothing changed", file=sys.stderr)
            return 1
        action = decide(before)
        if action is None:
            return 0
        args, confirmed = action
        run(klicky, args, timeout)
        if not confirmed(read_status(klicky, timeout)):
            raise Unavailable("the change was not confirmed")
    except Unavailable as error:
        print(f"klicky-waybar: {error}", file=sys.stderr)
        return 1
    return 0


def toggle(klicky, timeout=TIMEOUT):
    def decide(status):
        if status.paused:
            return ["resume"], lambda after: after.running and not after.paused
        return ["pause"], lambda after: after.running and after.paused

    return _act(klicky, decide, timeout)


def change_volume(klicky, direction, timeout=TIMEOUT):
    def decide(status):
        level = round(min(1.0, max(0.0, status.volume + direction * STEP)), 2)
        if level == status.volume:
            return None
        return (
            ["volume", f"{level:.2f}"],
            lambda after: after.running
            and after.paused == status.paused
            and abs(after.volume - level) < 0.005,
        )

    return _act(klicky, decide, timeout)


def _update_result(klicky, timeout):
    try:
        lines = run(klicky, ["update", "--check"], timeout).decode("utf-8").splitlines()
    except UnicodeError:
        raise Unavailable("invalid update summary") from None
    if len(lines) < 4:
        raise Unavailable("invalid update summary")
    version = r"[0-9]{1,20}(?:\.[0-9]{1,20}){2}"
    installed = re.fullmatch(rf"Installed: ({version})", lines[0])
    latest = re.fullmatch(rf"Latest stable: ({version})", lines[1])
    if not installed or not latest or not lines[2].startswith("Installation: "):
        raise Unavailable("invalid update summary")
    guidance = {
        "Installation: APT": "check APT availability",
        "Installation: pacman": "check pacman availability",
        "Installation: source, portable or unrecognized installation": "update manually",
    }.get(lines[2], "see update terminal")
    if lines[3] == "A newer stable release is available.":
        return "available", f"Klicky {installed[1]}: GitHub {latest[1]} available ({guidance})"
    if lines[3] == "This build is at or ahead of the latest stable release.":
        return "current", f"Klicky {installed[1]}: current ({guidance})"
    raise Unavailable("invalid update summary")


def check_update(klicky, timeout=UPDATE_TIMEOUT):
    try:
        with contextlib.ExitStack() as locks:
            try:
                locks.enter_context(_locked(0, UPDATE_CHECK_LOCK))
            except Busy:
                return 0
            try:
                handle = locks.enter_context(_locked(UPDATE_CACHE_WAIT, UPDATE_STATUS_FILE))
            except Busy:
                raise Unavailable("timed out waiting for update status") from None
            try:
                state, label = _update_result(klicky, timeout)
            except Unavailable:
                state, label = "error", "Klicky update check failed"
            handle.seek(0)
            handle.truncate()
            handle.write(f"{state}\n{label}".encode("utf-8"))
            handle.flush()
            return int(state == "error")
    except (Unavailable, OSError) as error:
        print(f"klicky-waybar: {error}", file=sys.stderr)
        return 1


def render_updates():
    state, label = "idle", "Klicky updates: check"
    try:
        with _locked(0, UPDATE_STATUS_FILE, shared=True) as handle:
            handle.seek(0)
            saved = handle.read(513)
        if saved:
            state, label = saved.decode("utf-8").split("\n", 1)
            if len(saved) > 512 or state not in ("available", "current", "error") or not label:
                raise ValueError("invalid cache")
    except Busy:
        state, label = "checking", "Klicky updates: checking"
    except (Unavailable, OSError, ValueError):
        state, label = "error", "Klicky updates unavailable"
    return {"text": _clean(label, 256), "alt": state, "class": state}


def open_update(klicky):
    if sys.stdin.isatty() and sys.stdout.isatty():
        try:
            os.execvp(klicky[0], [*klicky, "update"])
        except OSError:
            print("klicky-waybar: could not run Klicky", file=sys.stderr)
    else:
        print("klicky-waybar: open the update in an interactive terminal", file=sys.stderr)
    return 1


def main(argv, klicky=None):
    klicky = klicky or [os.environ.get("KLICKY_BIN") or "klicky"]
    if not argv:
        print(json.dumps(render(klicky)))
        return 0
    if argv == ["toggle"]:
        return toggle(klicky)
    if argv in (["up"], ["down"]):
        return change_volume(klicky, 1 if argv == ["up"] else -1)
    if argv == ["updates"]:
        print(json.dumps(render_updates()))
        return 0
    if argv == ["check-update"]:
        return check_update(klicky)
    if argv == ["update"]:
        return open_update(klicky)
    print("usage: klicky_waybar.py [toggle|up|down|updates|check-update|update]", file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
