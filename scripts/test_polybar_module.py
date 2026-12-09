#!/usr/bin/env python3
"""Exercise the Polybar adapter with a temporary CLI and runtime directory."""

import importlib.util
import json
import os
from pathlib import Path
import pty
import select
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

MODULE = Path(__file__).resolve().parents[1] / "packaging/polybar/klicky_polybar.py"
SPEC = importlib.util.spec_from_file_location("klicky_polybar", MODULE)
adapter = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(adapter)

FAKE_CLI = """#!/usr/bin/env python3
import json
import os
from pathlib import Path
import sys
import time

path = Path(os.environ["FAKE_KLICKY_STATE"])
args = sys.argv[1:]
with path.with_suffix(".log").open("a") as log:
    log.write(" ".join(args) + "\\n")
state = json.loads(path.read_text())
mode = state.get("mode")
if args == ["update", "--check", "--json"]:
    print("error: unexpected argument '--json' found", file=sys.stderr)
    sys.exit(2)
if args == ["status", "--json"]:
    if mode in ("timeout", "closed-stdout", "large-stdout"):
        path.with_suffix(".pid").write_text(str(os.getpid()))
        if mode == "large-stdout":
            sys.stdout.buffer.write(b"x" * (128 * 1024))
            sys.stdout.flush()
        if mode == "closed-stdout":
            os.close(1)
        time.sleep(30)
    if mode == "large-stderr":
        sys.stderr.buffer.write(b"x" * (128 * 1024))
    if mode == "failure":
        sys.exit(3)
    if mode == "non-utf8":
        sys.stdout.buffer.write(b"\\xff")
    else:
        print(state["raw"] if "raw" in state else json.dumps(state["status"]))
elif args in (["pause"], ["resume"]):
    if mode == "action-fails":
        sys.exit(5)
    if mode == "engine-stops":
        state["status"].update(running=False, process_exists=False, paused=False)
    elif mode != "action-ignored":
        state["status"]["paused"] = args == ["pause"]
    updated = path.with_suffix(".next")
    updated.write_text(json.dumps(state))
    updated.replace(path)
elif args == ["update", "--check"]:
    time.sleep(state.get("update_delay", 0))
    if mode == "update-failure":
        sys.exit(7)
    print(state["update_summary"])
elif args == ["update"] and sys.stdin.isatty() and sys.stdout.isatty():
    if input("Continue with this update route? [y/N] ").strip().lower() == "y":
        sys.exit(8)
    print("Cancelled; nothing was changed.")
else:
    sys.exit(9)
"""


def status(**overrides):
    return {
        "schema_version": 1,
        "running": True,
        "process_exists": True,
        "paused": False,
        "sound_pack": "eg-oreo",
        "volume": 0.8,
    } | overrides


CURRENT_SUMMARY = (
    "Installed: 0.8.0\nLatest stable: 0.8.0\nInstallation: APT\n"
    "This build is at or ahead of the latest stable release."
)
NEWER_SUMMARY = (
    "Installed: 0.8.0\nLatest stable: 0.9.0\nInstallation: pacman\n"
    "A newer stable release is available."
)


class TestPolybar(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.fake = self.root / "fake klicky"
        self.fake.write_text(FAKE_CLI, encoding="utf-8")
        self.fake.chmod(0o700)
        self.state = self.root / "state.json"
        self.runtime = self.root / "runtime"
        self.runtime.mkdir(mode=0o700)
        self.env = {
            "FAKE_KLICKY_STATE": str(self.state),
            "KLICKY_BIN": str(self.fake),
            "XDG_RUNTIME_DIR": str(self.runtime),
            "HOME": str(self.root),
        }
        env = mock.patch.dict(os.environ, self.env)
        env.start()
        self.addCleanup(env.stop)
        self.configure()

    def configure(self, current=None, **options):
        data = {"status": status() if current is None else current, **options}
        self.state.write_text(json.dumps(data), encoding="utf-8")
        self.state.with_suffix(".log").unlink(missing_ok=True)

    def invoke(self, *args):
        return subprocess.run(
            [sys.executable, "-B", str(MODULE), *args],
            capture_output=True,
            text=True,
            timeout=8,
        )

    def calls(self):
        log = self.state.with_suffix(".log")
        return log.read_text(encoding="utf-8").splitlines() if log.exists() else []

    def test_fixed_labels_and_read_only_refresh(self):
        for current, label in [
            (status(sound_pack="%{A1:unexpected:} \n %{A}"), "Klicky running"),
            (status(paused=True), "Klicky paused"),
            (status(running=False, process_exists=False), "Klicky off"),
            (status(running=False), "Klicky starting"),
        ]:
            with self.subTest(label=label):
                self.configure(current)
                result = self.invoke()
                self.assertEqual((result.returncode, result.stdout, result.stderr), (0, label + "\n", ""))
                self.assertEqual(self.calls(), ["status --json"])

    def test_invalid_status_is_unavailable(self):
        for options in [
            {"current": status(schema_version=2)},
            {"current": status(schema_version=True)},
            {"current": status(process_exists=1)},
            {"current": status(process_exists=False)},
            {"current": {"schema_version": 1, "running": True, "process_exists": True}},
            {"raw": "[]"},
            {"raw": "[not valid JSON"},
            {"raw": "[" * 1500 + "0" + "]" * 1500},
            {"raw": json.dumps(status(volume=float("nan")))},
            {"mode": "non-utf8"},
            {"mode": "failure"},
        ]:
            with self.subTest(options=options):
                self.configure(**options)
                result = self.invoke()
                self.assertEqual((result.returncode, result.stdout), (0, "Klicky unavailable\n"))
                self.assertEqual(self.invoke("toggle").returncode, 1)
                self.assertEqual(self.calls(), ["status --json"] * 2)

    def test_missing_cli_is_unavailable(self):
        with mock.patch.dict(os.environ, {"KLICKY_BIN": str(self.root / "missing")}):
            self.assertEqual(self.invoke().stdout, "Klicky unavailable\n")
            self.assertEqual(self.invoke("toggle").returncode, 1)
        self.assertEqual(self.calls(), [])

    def test_uses_path_by_default(self):
        binary = self.root / "klicky"
        binary.symlink_to(self.fake)
        with mock.patch.dict(os.environ, {"KLICKY_BIN": "", "PATH": f"{self.root}:{os.environ['PATH']}"}):
            self.assertEqual(self.invoke().stdout, "Klicky running\n")

    def test_click_reads_and_confirms_both_transitions(self):
        self.assertEqual(self.invoke("toggle").returncode, 0)
        self.assertEqual(self.invoke("toggle").returncode, 0)
        self.assertEqual(self.calls(), [
            "status --json", "pause", "status --json",
            "status --json", "resume", "status --json",
        ])
        self.assertEqual(self.invoke().stdout, "Klicky running\n")

    def test_click_leaves_stopped_or_starting_engine_alone(self):
        for process_exists in (False, True):
            with self.subTest(process_exists=process_exists):
                self.configure(status(running=False, process_exists=process_exists))
                result = self.invoke("toggle")
                self.assertEqual(result.returncode, 1)
                self.assertEqual(self.calls(), ["status --json"])

    def test_failed_and_unconfirmed_actions(self):
        for mode, calls in [
            ("action-fails", ["status --json", "pause"]),
            ("action-ignored", ["status --json", "pause", "status --json"]),
            ("engine-stops", ["status --json", "pause", "status --json"]),
        ]:
            with self.subTest(mode=mode):
                self.configure(mode=mode)
                result = self.invoke("toggle")
                self.assertEqual(result.returncode, 1)
                self.assertTrue(result.stderr)
                self.assertEqual(self.calls(), calls)
        self.assertEqual(self.invoke().stdout, "Klicky off\n")
        self.configure()
        self.assertEqual(self.invoke().stdout, "Klicky running\n")

    def test_timeout_and_oversized_output_kill_and_reap_child(self):
        for mode, message, timeout in [
            ("timeout", "did not answer", 0.5),
            ("closed-stdout", "did not answer", 0.5),
            ("large-stdout", "printed too much", 3),
        ]:
            with self.subTest(mode=mode):
                self.configure(mode=mode)
                with self.assertRaisesRegex(adapter.Unavailable, message):
                    adapter.read_state([str(self.fake)], timeout)
                pid = int(self.state.with_suffix(".pid").read_text(encoding="utf-8"))
                with self.assertRaises(ProcessLookupError):
                    os.kill(pid, 0)

    def test_large_stderr_is_discarded(self):
        self.configure(mode="large-stderr")
        result = self.invoke()
        self.assertEqual((result.returncode, result.stdout, result.stderr), (0, "Klicky running\n", ""))

    def test_overlapping_click_is_ignored_across_processes(self):
        with adapter.control_lock():
            result = self.invoke("toggle")
        self.assertEqual(result.returncode, 1)
        self.assertIn("another click", result.stderr)
        self.assertEqual(self.calls(), [])
        self.assertEqual(self.invoke("toggle").returncode, 0)

    def test_fallback_lock_is_private_and_rejects_symlinks(self):
        with mock.patch.dict(os.environ, {"XDG_RUNTIME_DIR": ""}):
            self.assertEqual(self.invoke("toggle").returncode, 0)
            private = self.root / ".klicky-controls"
            lock = private / "klicky-polybar.lock"
            self.assertEqual(private.stat().st_mode & 0o777, 0o700)
            self.assertEqual(lock.stat().st_mode & 0o777, 0o600)
            lock.unlink()
            lock.symlink_to(self.fake)
            self.configure()
            self.assertEqual(self.invoke("toggle").returncode, 1)
            self.assertEqual(self.calls(), [])

    def test_update_labels_use_only_validated_versions_and_fixed_guidance(self):
        for summary, label in [
            (CURRENT_SUMMARY, "Klicky 0.8.0: current (check APT availability)"),
            (NEWER_SUMMARY, "Klicky 0.8.0: GitHub 0.9.0 available (check pacman availability)"),
            (NEWER_SUMMARY.replace("pacman", "source, portable or unrecognized installation"),
             "Klicky 0.8.0: GitHub 0.9.0 available (update manually)"),
            (NEWER_SUMMARY.replace("pacman", "%{A1:untrusted:}"),
             "Klicky 0.8.0: GitHub 0.9.0 available (see update terminal)"),
        ]:
            with self.subTest(label=label):
                self.configure(update_summary=summary)
                self.assertEqual(adapter.update_label([str(self.fake)]), label)
                self.assertEqual(self.calls(), ["update --check --json", "update --check"])

    def test_malformed_update_summary_and_timeout(self):
        for summary in ("", NEWER_SUMMARY.replace("0.9.0", "%{A1:untrusted:}"),
                        NEWER_SUMMARY.replace("A newer stable release is available.", "Unexpected")):
            self.configure(update_summary=summary)
            with self.assertRaisesRegex(adapter.Unavailable, "invalid update summary"):
                adapter.update_label([str(self.fake)])
        self.configure(update_summary=NEWER_SUMMARY, update_delay=30)
        with self.assertRaisesRegex(adapter.Unavailable, "did not answer"):
            adapter.update_label([str(self.fake)], timeout=0.5)

    def test_update_watcher_is_idle_until_clicked_and_ignores_busy_clicks(self):
        self.configure(status(paused=True), update_summary=CURRENT_SUMMARY, update_delay=0.35)
        with subprocess.Popen(
            [sys.executable, "-B", MODULE, "updates"], stdout=subprocess.PIPE, bufsize=0,
        ) as watcher:
            def label():
                self.assertTrue(select.select([watcher.stdout], [], [], 4)[0], "update label timed out")
                return watcher.stdout.readline().decode().strip()

            try:
                self.assertEqual(label(), "Klicky updates: check")
                self.assertFalse(select.select([watcher.stdout], [], [], 0.15)[0])
                self.assertEqual(self.calls(), [])

                watcher.send_signal(signal.SIGUSR1)
                self.assertEqual(label(), "Klicky updates: checking")
                watcher.send_signal(signal.SIGUSR1)
                self.assertEqual(label(), "Klicky 0.8.0: current (check APT availability)")
                self.assertFalse(select.select([watcher.stdout], [], [], 0.15)[0])
                self.assertEqual(self.calls(), ["update --check --json", "update --check"])

                self.configure(status(paused=True), mode="update-failure")
                watcher.send_signal(signal.SIGUSR1)
                self.assertEqual(label(), "Klicky updates: checking")
                self.assertEqual(label(), "Klicky updates: check failed")
                self.assertEqual(self.calls(), ["update --check --json", "update --check"])
                self.assertTrue(json.loads(self.state.read_text())["status"]["paused"])
            finally:
                watcher.terminate()
                watcher.wait(timeout=5)

    def test_update_requires_a_visible_terminal_and_keeps_cli_confirmation(self):
        result = self.invoke("update")
        self.assertEqual(result.returncode, 1)
        self.assertIn("interactive terminal", result.stderr)
        self.assertEqual(self.calls(), [])

        master, slave = pty.openpty()
        try:
            with subprocess.Popen(
                [sys.executable, "-B", MODULE, "update"], stdin=slave, stdout=slave, stderr=slave,
            ) as updater:
                def read_until(marker):
                    output = bytearray()
                    deadline = time.monotonic() + 4
                    while marker not in output:
                        remaining = deadline - time.monotonic()
                        self.assertGreater(remaining, 0, output)
                        self.assertTrue(select.select([master], [], [], remaining)[0], output)
                        output.extend(os.read(master, 4096))

                try:
                    read_until(b"[y/N]")
                    os.write(master, b"n\n")
                    read_until(b"Cancelled; nothing was changed.")
                    self.assertEqual(updater.wait(timeout=4), 0)
                finally:
                    if updater.poll() is None:
                        updater.kill()
            self.assertEqual(self.calls(), ["update"])
        finally:
            os.close(master)
            os.close(slave)


if __name__ == "__main__":
    unittest.main()
