#!/usr/bin/env python3
"""i3blocks block for Klicky. Standard library only.

    klicky_i3blocks.py          print the block (full text, short text, optional colour)
    klicky_i3blocks.py toggle   pause or resume a confirmed, responsive engine
    klicky_i3blocks.py up       raise the volume by 0.05
    klicky_i3blocks.py down     lower the volume by 0.05

With no argument it also handles a click: i3blocks 1.5 sets `button` (older versions set
BLOCK_BUTTON) and runs the block again. Left click toggles pause; wheel up and down change
the volume. It talks to the engine only through `klicky status --json`, `pause`, `resume`
and `volume`, and never starts it. Set KLICKY_BIN to use a klicky that is not on PATH.
"""
from __future__ import annotations

import contextlib
import json
import math
import os
import subprocess
import sys
import tempfile
import time

try:
    import fcntl
except ImportError:  # i3blocks does not run on Windows; this keeps the tests runnable elsewhere
    fcntl = None
    import msvcrt

TIMEOUT = 5  # seconds per CLI call; the engine's own request deadline is 3 s
MAX_OUTPUT = 64 * 1024
STEP = 0.05


class Unavailable(Exception):
    """The CLI could not be run, or its answer cannot be trusted."""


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


def run(klicky, args, timeout=TIMEOUT):
    try:
        done = subprocess.run(
            [*klicky, *args],
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired:
        raise Unavailable("klicky did not answer in time") from None
    except OSError:
        raise Unavailable("klicky could not be run") from None
    if done.returncode != 0:
        raise Unavailable(f"klicky exited with status {done.returncode}")
    if len(done.stdout) > MAX_OUTPUT:
        raise Unavailable("klicky printed too much")
    return done.stdout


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
    if (
        type(volume) not in (int, float)
        or not math.isfinite(volume)
        or not 0.0 <= volume <= 1.0
    ):
        raise Unavailable("klicky reported an invalid volume")
    pack = data.get("sound_pack")
    if not isinstance(pack, str):
        raise Unavailable("unsupported status schema; update Klicky")
    return Status(data["running"], data["process_exists"], data["paused"], volume, pack)


COLORS = {"paused": "#E5C07B", "stopped": "#888888", "starting": "#888888", "error": "#E06C75"}


def render(klicky, timeout=TIMEOUT):
    """Return (full_text, short_text, colour or None). Nothing from the CLI is printed."""
    try:
        status = read_status(klicky, timeout)
    except Unavailable:
        return "Klicky ?", "K ?", COLORS["error"]
    percent = round(status.volume * 100)
    full, short = {
        "running": (f"Klicky {percent}%", f"K {percent}%"),
        "paused": ("Klicky paused", "K paused"),
        "stopped": ("Klicky off", "K off"),
        "starting": ("Klicky ...", "K ..."),
    }[status.state]
    return full, short, COLORS.get(status.state)


@contextlib.contextmanager
def _exclusive(wait):
    """One control action at a time per user, so overlapping scrolls and clicks queue."""
    directory = os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir()
    uid = os.getuid() if hasattr(os, "getuid") else 0
    path = os.path.join(directory, f"klicky-i3blocks-{uid}.lock")
    try:
        handle = open(path, "a+b")
    except OSError:
        raise Unavailable("could not open the control lock") from None
    try:
        deadline = time.monotonic() + wait
        while True:
            try:
                if fcntl:
                    fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
                else:
                    handle.seek(0)
                    msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
                break
            except OSError:
                if time.monotonic() >= deadline:
                    raise Unavailable("another Klicky action is still running") from None
                time.sleep(0.02)
        try:
            yield
        finally:
            if not fcntl:
                handle.seek(0)
                msvcrt.locking(handle.fileno(), msvcrt.LK_UNLCK, 1)
    finally:
        handle.close()


def _act(klicky, decide, timeout=TIMEOUT):
    """Re-read the state, run one command, then confirm it took effect."""
    try:
        with _exclusive(timeout * 4):
            return _act_locked(klicky, decide, timeout)
    except Unavailable as error:
        print(f"klicky-i3blocks: {error}", file=sys.stderr)
        return 1


def _act_locked(klicky, decide, timeout):
    try:
        before = read_status(klicky, timeout)
        if not before.running:
            print(f"klicky-i3blocks: engine is {before.state}; nothing changed", file=sys.stderr)
            return 1
        action = decide(before)
        if action is None:
            return 0
        args, confirmed = action
        run(klicky, args, timeout)
        if not confirmed(read_status(klicky, timeout)):
            raise Unavailable("the change was not confirmed")
    except Unavailable as error:
        print(f"klicky-i3blocks: {error}", file=sys.stderr)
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
        if level == round(status.volume, 2):
            return None
        return (
            ["volume", f"{level:.2f}"],
            lambda after: after.running
            and after.paused == status.paused
            and abs(after.volume - level) < 0.005,
        )

    return _act(klicky, decide, timeout)


def show(klicky):
    full, short, color = render(klicky)
    print(full)
    print(short)
    if color:
        print(color)


def main(argv, klicky=None):
    klicky = klicky or [os.environ.get("KLICKY_BIN") or "klicky"]
    if argv in (["toggle"], ["up"], ["down"]):
        action = argv[0]
    elif not argv:
        action = {"1": "toggle", "4": "up", "5": "down"}.get(
            os.environ.get("button") or os.environ.get("BLOCK_BUTTON") or ""
        )
    else:
        print("usage: klicky_i3blocks.py [toggle|up|down]", file=sys.stderr)
        return 2
    if action:
        # A failed action reports on stderr; the block is still refreshed below.
        if action == "toggle":
            toggle(klicky)
        else:
            change_volume(klicky, 1 if action == "up" else -1)
    show(klicky)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
