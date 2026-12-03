#!/usr/bin/env python3
"""Show Klicky state in Polybar or toggle Pause on a responsive engine."""

import contextlib
import enum
import fcntl
import json
import os
import selectors
import stat
import subprocess
import sys
import time
from pathlib import Path

TIMEOUT = 5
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


def main(args):
    klicky = [os.environ.get("KLICKY_BIN") or "klicky"]
    if args == ["toggle"]:
        try:
            toggle(klicky)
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
        print("Usage: klicky_polybar.py [toggle]", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
