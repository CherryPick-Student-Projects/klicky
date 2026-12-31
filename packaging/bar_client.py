"""Canonical standard-library client embedded in standalone bar adapters.

Run scripts/sync-bar-clients.py after editing this file. Adapter rendering,
lock names and event handling stay in their respective standalone scripts.
"""
import contextlib
import json
import os
import queue
import re
import signal
import stat
import subprocess
import sys
import tempfile
import threading
import time

try:
    import fcntl
except ImportError:
    fcntl = None
    import msvcrt

TIMEOUT = 5
MAX_OUTPUT = 64 * 1024
STEP = 0.05
CONTROL_LOCK = "klicky-bar.lock"
ADAPTER_NAME = "klicky-bar"



class Unavailable(Exception):
    """The CLI could not be run, or its answer cannot be trusted."""


class Busy(Unavailable):
    """Another action holds the lock."""


class CommandFailure(Unavailable):
    def __init__(self, code, diagnostic):
        super().__init__(f"klicky exited with status {code}")
        self.code = code
        self.diagnostic = diagnostic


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


def _stop_command(child, readers, deadline):
    """Stop the command group before reaping its leader, then bound reader cleanup."""
    if child.returncode is None:
        if os.name == "posix":
            # An unreaped leader keeps its process-group ID, so this cannot hit a reused PID.
            with contextlib.suppress(OSError):
                os.killpg(child.pid, signal.SIGKILL)
        child.kill()
        child.wait()
    # Killing the group closes descendants' copies of the pipes, so readers reach EOF.
    for reader in readers:
        reader.join(max(0, deadline - time.monotonic()))


def run(klicky, args, timeout=TIMEOUT, diagnostics=False):
    deadline = time.monotonic() + timeout
    # A private group lets cleanup stop descendants that inherited the pipes.
    group = {"start_new_session": True} if os.name == "posix" else {}
    try:
        child = subprocess.Popen(
            [*klicky, *args],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE if diagnostics else subprocess.DEVNULL,
            **group,
        )
    except OSError:
        raise Unavailable("klicky could not be run") from None
    output = queue.Queue(maxsize=1)
    # A reader thread supports the same bounded pipe read on Linux and Windows.
    reader = threading.Thread(target=_read_output, args=(child.stdout, output), daemon=True)
    readers = [reader]
    errors = queue.Queue(maxsize=1)
    try:
        reader.start()
        if diagnostics:
            diagnostic_reader = threading.Thread(target=_read_output, args=(child.stderr, errors), daemon=True)
            readers.append(diagnostic_reader)
            diagnostic_reader.start()
        captured = output.get(timeout=max(0, deadline - time.monotonic()))
        if isinstance(captured, OSError):
            raise Unavailable("klicky output could not be read")
        if len(captured) > MAX_OUTPUT:
            raise Unavailable("klicky printed too much")
        diagnostic = b""
        if diagnostics:
            diagnostic = errors.get(timeout=max(0, deadline - time.monotonic()))
            if isinstance(diagnostic, OSError):
                raise Unavailable("klicky diagnostic could not be read")
            if len(diagnostic) > MAX_OUTPUT:
                raise Unavailable("klicky printed too much")
        code = child.wait(timeout=max(0, deadline - time.monotonic()))
        if code != 0:
            if diagnostics:
                raise CommandFailure(code, diagnostic)
            raise Unavailable(f"klicky exited with status {code}")
        return captured
    except (queue.Empty, subprocess.TimeoutExpired):
        raise Unavailable("klicky did not answer in time") from None
    finally:
        _stop_command(child, readers, deadline)


def _reject_constant(name):
    raise ValueError(name)


def read_status(klicky, timeout=TIMEOUT):
    raw = run(klicky, ["status", "--json"], timeout)
    try:
        data = json.loads(raw.decode("utf-8"), parse_constant=_reject_constant)
    except (ValueError, RecursionError):
        raise Unavailable("klicky printed invalid JSON") from None
    if not isinstance(data, dict):
        raise Unavailable("klicky printed unexpected JSON")
    version = data.get("schema_version")
    if type(version) is not int or version != 1:
        raise Unavailable("unsupported status schema; update Klicky")
    for key in ("running", "process_exists", "paused"):
        if type(data.get(key)) is not bool:
            raise Unavailable("unsupported status schema; update Klicky")
    if data["running"] and not data["process_exists"] or data["paused"] and not data["running"]:
        raise Unavailable("inconsistent Klicky process state")
    volume = data.get("volume")
    if type(volume) not in (int, float) or not 0 <= volume <= 1:
        raise Unavailable("klicky reported an invalid volume")
    pack = data.get("sound_pack")
    if not isinstance(pack, str):
        raise Unavailable("unsupported status schema; update Klicky")
    return Status(data["running"], data["process_exists"], data["paused"], volume, pack)


def _open_control_lock(name):
    if not fcntl:
        # Windows is only used to run the adapter tests.
        directory = os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir()
        fd = os.open(os.path.join(directory, name), os.O_RDWR | os.O_CREAT | os.O_BINARY)
        return os.fdopen(fd, "r+b")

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

    if not os.path.isabs(directory):
        raise OSError("control lock directory must be absolute")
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
def _locked(wait, name=None, shared=False):
    """Serialize actions and allow concurrent reads of the update status."""
    name = CONTROL_LOCK if name is None else name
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


def _update_result(klicky, timeout):
    deadline = time.monotonic() + timeout
    try:
        raw = run(klicky, ["update", "--check", "--json"], timeout, diagnostics=True)
    except CommandFailure as error:
        # Only Clap's explicit unsupported flag permits old-engine compatibility.
        # Network failures, malformed results and timeouts never repeat a check.
        if error.code != 2 or not re.search(
            rb"(?m)^error: (?:unexpected|unrecognized) (?:argument|option) ['\"]--json['\"]",
            error.diagnostic,
        ):
            raise
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise Unavailable("klicky did not answer in time")
        return _legacy_update_result(klicky, remaining)
    try:
        data = json.loads(raw.decode("utf-8"), parse_constant=_reject_constant)
        version = r"[0-9]{1,20}(?:\.[0-9]{1,20}){2}"
        if not isinstance(data, dict) or type(data.get("schema_version")) is not int or data["schema_version"] != 1:
            raise ValueError()
        versions = []
        for key in ("installed", "latest"):
            value = data.get(key)
            if not isinstance(value, str) or not re.fullmatch(version, value):
                raise ValueError()
            parsed = tuple(map(int, value.split(".")))
            if any(part > 2**64 - 1 for part in parsed):
                raise ValueError()
            versions.append(parsed)
        if type(data.get("newer")) is not bool or data["newer"] != (versions[1] > versions[0]):
            raise ValueError()
        if data.get("route") not in ("store", "standalone", "scoop", "homebrew", "apt", "pacman", "manual"):
            raise ValueError()
        if not isinstance(data.get("summary"), str) or not 1 <= len(data["summary"]) <= 4096:
            raise ValueError()
    except (ValueError, TypeError, RecursionError):
        raise Unavailable("invalid update result") from None
    guidance = {"apt": "check APT availability", "pacman": "check pacman availability", "manual": "update manually"}.get(data["route"], "see update terminal")
    if data["newer"]:
        return "available", f"Klicky {data['installed']}: GitHub {data['latest']} available ({guidance})"
    return "current", f"Klicky {data['installed']}: current ({guidance})"


def _legacy_update_result(klicky, timeout):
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


def _act(klicky, decide, timeout=TIMEOUT):
    """Re-read the state, run one command, then confirm it took effect."""
    try:
        with _locked(timeout * 4):
            return _act_locked(klicky, decide, timeout)
    except Unavailable as error:
        print(f"{ADAPTER_NAME}: {error}", file=sys.stderr)
        return 1


def _act_locked(klicky, decide, timeout):
    try:
        before = read_status(klicky, timeout)
        if not before.running:
            print(f"{ADAPTER_NAME}: engine is {before.state}; nothing changed", file=sys.stderr)
            return 1
        action = decide(before)
        if action is None:
            return 0
        args, confirmed = action
        run(klicky, args, timeout)
        if not confirmed(read_status(klicky, timeout)):
            raise Unavailable("the change was not confirmed")
    except Unavailable as error:
        print(f"{ADAPTER_NAME}: {error}", file=sys.stderr)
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
