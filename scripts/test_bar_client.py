#!/usr/bin/env python3
"""Checks that bar-client commands release their pipe readers and keep successful helpers."""
from __future__ import annotations

import contextlib
import importlib.util
import os
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
spec = importlib.util.spec_from_file_location("bar_client", ROOT / "packaging/bar_client.py")
bar = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bar)

# The leader prints and exits, but a descendant keeps the inherited stdout open.
# The descendant lives far longer than the test, so retained readers are observed
# deterministically; the fix must stop the command group instead of waiting for it.
LONG_DESCENDANT = "import pathlib,sys,time; pathlib.Path(sys.argv[1]).write_text('ready'); time.sleep(30)"
STDOUT_LEADER = (
    "import subprocess,sys; subprocess.Popen([sys.executable,'-c',"
    f"{LONG_DESCENDANT!r},sys.argv[1]],stdin=subprocess.DEVNULL,"
    "stderr=subprocess.DEVNULL); print('ready',flush=True)"
)
# The descendant inherits stderr but not stdout, so only the diagnostic reader is held.
STDERR_LEADER = (
    "import subprocess,sys; subprocess.Popen([sys.executable,'-c',"
    f"{LONG_DESCENDANT!r},sys.argv[1]],stdin=subprocess.DEVNULL,"
    "stdout=subprocess.DEVNULL); print('ready',flush=True)"
)


@unittest.skipUnless(os.name == "posix", "descendant cleanup uses POSIX process groups")
class TimeoutCleanupTest(unittest.TestCase):
    def assert_readers_released(self, leader, diagnostics=False):
        before = threading.active_count()
        started = []
        real_popen = subprocess.Popen
        real_killpg = os.killpg
        terminated = set()
        with tempfile.TemporaryDirectory() as directory:
            marker = Path(directory) / "descendant-ready"

            def start_ready(*args, **kwargs):
                self.assertIs(kwargs.get("start_new_session"), True,
                              "production cleanup requires a private process group")
                # Keep cleanup isolated even when checking the old implementation.
                kwargs["start_new_session"] = True
                child = real_popen(*args, **kwargs)
                started.append(child)
                # Returns as soon as the marker exists; the bound only matters on a badly loaded runner.
                deadline = time.monotonic() + 30
                while not marker.exists() and time.monotonic() < deadline:
                    time.sleep(0.01)
                self.assertTrue(marker.exists(), "descendant never inherited the test pipe")
                return child

            def stop_owned_group(pid, signum):
                try:
                    real_killpg(pid, signum)
                except ProcessLookupError:
                    terminated.add(pid)
                    raise
                else:
                    terminated.add(pid)

            try:
                with (
                    mock.patch.object(bar.subprocess, "Popen", side_effect=start_ready),
                    mock.patch.object(bar.os, "killpg", side_effect=stop_owned_group),
                ):
                    for _ in range(5):
                        marker.unlink(missing_ok=True)
                        with self.assertRaises(bar.Unavailable):
                            bar.run([sys.executable, "-c", leader, str(marker)], [],
                                    timeout=0.15, diagnostics=diagnostics)
                deadline = time.monotonic() + 2
                while threading.active_count() > before and time.monotonic() < deadline:
                    time.sleep(0.01)
                after = threading.active_count()
                self.assertEqual(before, after, f"retained {after - before} pipe reader thread(s)")
            finally:
                for child in started:
                    if child.pid not in terminated:
                        with contextlib.suppress(ProcessLookupError):
                            real_killpg(child.pid, signal.SIGKILL)
                    child.wait()
                deadline = time.monotonic() + 2
                while threading.active_count() > before and time.monotonic() < deadline:
                    time.sleep(0.01)

    def test_timed_out_calls_release_stdout_readers(self):
        self.assert_readers_released(STDOUT_LEADER)

    def test_timed_out_calls_release_stderr_readers(self):
        self.assert_readers_released(STDERR_LEADER, diagnostics=True)

    def test_successful_command_keeps_helper_running(self):
        with tempfile.TemporaryDirectory() as directory:
            marker = Path(directory) / "helper-finished"
            helper = (
                "import time,pathlib,sys; time.sleep(1); "
                "pathlib.Path(sys.argv[1]).write_text('done')"
            )
            leader = (
                "import subprocess,sys; subprocess.Popen([sys.executable,'-c',"
                f"{helper!r},sys.argv[1]],stdin=subprocess.DEVNULL,"
                "stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL); print('ok',flush=True)"
            )
            output = bar.run([sys.executable, "-c", leader, str(marker)], [], timeout=5)
            self.assertEqual(output.strip(), b"ok")
            deadline = time.monotonic() + 5
            while not marker.exists() and time.monotonic() < deadline:
                time.sleep(0.05)
            self.assertTrue(marker.exists(), "successful command's helper was killed")


if __name__ == "__main__":
    unittest.main()
