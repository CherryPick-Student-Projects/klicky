#!/usr/bin/env python3
"""Show Klicky playback state and offer opt-in update controls in Polybar."""

import contextlib
import enum
import fcntl
import json
import os
import re
import selectors
import signal
import stat
import subprocess
import sys
import time
from pathlib import Path

TIMEOUT = 5
UPDATE_TIMEOUT = 25
MAX_OUTPUT = 64 * 1024


class Unavailable(Exception):
    """The CLI or its response could not be used."""


class State(enum.Enum):
    RUNNING = "Klicky running"
    PAUSED = "Klicky paused"
    STOPPED = "Klicky off"
    STARTING = "Klicky starting"
    UNAVAILABLE = "Klicky unavailable"


def run(klicky, args, timeout):
    deadline = time.monotonic() + timeout
    try:
        with subprocess.Popen(
            [*klicky, *args], stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        ) as child:
            try:
                with selectors.DefaultSelector() as ready:
                    ready.register(child.stdout, selectors.EVENT_READ)
                    output = bytearray()
                    while True:
                        remaining = deadline - time.monotonic()
                        if remaining <= 0 or not ready.select(remaining):
                            raise Unavailable("Klicky did not answer in time")
                        chunk = os.read(child.stdout.fileno(), min(8192, MAX_OUTPUT + 1 - len(output)))
                        if not chunk:
                            break
                        output.extend(chunk)
                        if len(output) > MAX_OUTPUT:
                            raise Unavailable("Klicky printed too much")
                if child.wait(timeout=max(0, deadline - time.monotonic())) != 0:
                    raise Unavailable("Klicky command failed")
                return output
            finally:
                if child.poll() is None:
                    child.kill()
    except subprocess.TimeoutExpired:
        raise Unavailable("Klicky did not answer in time") from None
    except OSError:
        raise Unavailable("Klicky could not be run") from None


def reject_constant(value):
    raise ValueError(value)


def read_state(klicky, timeout=TIMEOUT):
    raw = run(klicky, ["status", "--json"], timeout)
    try:
        status = json.loads(raw.decode("utf-8"), parse_constant=reject_constant)
    except (ValueError, RecursionError):
        raise Unavailable("Klicky printed invalid status JSON") from None
    if not isinstance(status, dict):
        raise Unavailable("unsupported Klicky status schema")
    version = status.get("schema_version")
    if type(version) is not int or version != 1:
        raise Unavailable("unsupported Klicky status schema")
    if any(type(status.get(key)) is not bool for key in ("running", "process_exists", "paused")):
        raise Unavailable("unsupported Klicky status schema")
    if status["running"]:
        if not status["process_exists"]:
            raise Unavailable("inconsistent Klicky process state")
        return State.PAUSED if status["paused"] else State.RUNNING
    return State.STARTING if status["process_exists"] else State.STOPPED


@contextlib.contextmanager
def control_lock():
    runtime = os.environ.get("XDG_RUNTIME_DIR")
    folder = Path(runtime or os.path.expanduser("~/.klicky-controls"))
    try:
        if not folder.is_absolute():
            raise OSError("relative control lock directory")
        if not runtime:
            folder.mkdir(mode=0o700, exist_ok=True)
        directory_fd = os.open(folder, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            info = os.fstat(directory_fd)
            if info.st_uid != os.geteuid() or info.st_mode & 0o077:
                raise OSError("control lock directory is not private")
            flags = os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK
            fd = os.open("klicky-polybar.lock", flags, 0o600, dir_fd=directory_fd)
        finally:
            os.close(directory_fd)
    except OSError:
        raise Unavailable("could not open the control lock") from None
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o077:
            raise Unavailable("control lock is not a private file")
        try:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise Unavailable("another click is still being handled") from None
        except OSError:
            raise Unavailable("could not take the control lock") from None
        yield
    finally:
        os.close(fd)


def toggle(klicky, timeout=TIMEOUT):
    with control_lock():
        before = read_state(klicky, timeout)
        if before not in (State.RUNNING, State.PAUSED):
            raise Unavailable("Klicky is not responsive")
        command, expected = ("resume", State.RUNNING) if before is State.PAUSED else ("pause", State.PAUSED)
        run(klicky, [command], timeout)
        if read_state(klicky, timeout) is not expected:
            raise Unavailable("could not confirm the change")


def update_label(klicky, timeout=UPDATE_TIMEOUT):
    try:
        lines = run(klicky, ["update", "--check"], timeout).decode("utf-8").splitlines()
    except UnicodeError:
        raise Unavailable("Klicky printed an invalid update summary") from None
    if len(lines) < 4:
        raise Unavailable("Klicky printed an invalid update summary")
    version = r"[0-9]{1,20}(?:\.[0-9]{1,20}){2}"
    installed = re.fullmatch(rf"Installed: ({version})", lines[0])
    latest = re.fullmatch(rf"Latest stable: ({version})", lines[1])
    if not installed or not latest or not lines[2].startswith("Installation: "):
        raise Unavailable("Klicky printed an invalid update summary")
    if lines[3] == "A newer stable release is available.":
        result = f"GitHub {latest[1]} available"
    elif lines[3] == "This build is at or ahead of the latest stable release.":
        result = "current"
    else:
        raise Unavailable("Klicky printed an invalid update summary")
    # Display only validated version numbers and built-in labels, never CLI markup.
    guidance = {
        "Installation: APT": "check APT availability",
        "Installation: pacman": "check pacman availability",
        "Installation: source, portable or unrecognized installation": "update manually",
    }.get(lines[2], "see update terminal")
    return f"Klicky {installed[1]}: {result} ({guidance})"


def watch_updates(klicky):
    # Polybar signals this tail process only when its update module is clicked.
    trigger = {signal.SIGUSR1}
    mask = signal.pthread_sigmask(signal.SIG_BLOCK, trigger)
    try:
        print("Klicky updates: check", flush=True)
        while True:
            signal.sigwait(trigger)
            print("Klicky updates: checking", flush=True)
            try:
                label = update_label(klicky)
            except Unavailable:
                label = "Klicky updates: check failed"
            # Standard signals coalesce; ignore clicks received during this check.
            signal.sigtimedwait(trigger, 0)
            print(label, flush=True)
    finally:
        signal.pthread_sigmask(signal.SIG_SETMASK, mask)


def open_update(klicky):
    if not sys.stdin.isatty() or not sys.stdout.isatty():
        raise Unavailable("open Klicky update in an interactive terminal")
    try:
        os.execvp(klicky[0], [*klicky, "update"])
    except OSError:
        raise Unavailable("Klicky could not be run") from None


def main(args):
    klicky = [os.environ.get("KLICKY_BIN") or "klicky"]
    if args == ["updates"]:
        watch_updates(klicky)
    elif args in (["toggle"], ["update"]):
        try:
            if args == ["toggle"]:
                toggle(klicky)
            else:
                open_update(klicky)
        except Unavailable as error:
            print(f"klicky-polybar: {error}", file=sys.stderr)
            return 1
    elif not args:
        try:
            state = read_state(klicky)
        except Unavailable:
            state = State.UNAVAILABLE
        # Fixed labels keep CLI text, including Polybar's %{...} tags, off the bar.
        print(state.value)
    else:
        print("Usage: klicky_polybar.py [toggle|updates|update]", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
