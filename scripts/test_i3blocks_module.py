#!/usr/bin/env python3
"""Checks the i3blocks adapter against a scripted fake `klicky`; no i3blocks or engine needed."""
from __future__ import annotations

import contextlib
import importlib.util
import io
import json
import os
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
MODULE = ROOT / "packaging/i3blocks/klicky_i3blocks.py"
spec = importlib.util.spec_from_file_location("klicky_i3blocks", MODULE)
block = importlib.util.module_from_spec(spec)
spec.loader.exec_module(block)

FAKE = r'''
import json, os, sys, time
path = os.environ["FAKE_STATE"]
state = json.load(open(path))
with open(path + ".log", "a") as log:
    log.write(" ".join(sys.argv[1:]) + "\n")
cmd = sys.argv[1:]
mode = state.get("mode", "ok")
if cmd == ["update", "--check", "--json"]:
    print("error: unexpected argument '--json' found", file=sys.stderr)
    sys.exit(2)
if mode == "sleep":
    time.sleep(30)
if cmd == ["status", "--json"]:
    if mode == "fail":
        sys.exit(3)
    sys.stdout.write(state["raw"] if "raw" in state else json.dumps(state["status"]))
    sys.exit(0)
if cmd == ["update", "--check"]:
    time.sleep(state.get("delay", 0))
    if mode == "update-failure":
        sys.exit(4)
    print(state.get("update_summary", ""))
    sys.exit(0)
if cmd == ["update"]:
    if input("Continue with this update route? [y/N] ").strip().lower() == "n":
        print("Update cancelled. Nothing was changed.")
    sys.exit(0)
if mode == "action_fails":
    sys.exit(4)
if mode == "engine_exits" and cmd[0] == "volume":
    # The engine went away between the status read and the command: the CLI saves offline.
    state["status"].update(running=False, process_exists=False, volume=float(cmd[1]))
    json.dump(state, open(path, "w"))
    sys.exit(0)
if mode != "action_noop":
    time.sleep(state.get("delay", 0))
    state = json.load(open(path))
    if cmd == ["pause"]:
        state["status"]["paused"] = True
    elif cmd == ["resume"]:
        state["status"]["paused"] = False
    elif cmd[0] == "volume":
        state["status"]["volume"] = float(cmd[1])
    json.dump(state, open(path, "w"))
'''


def status(**changes):
    value = {
        "schema_version": 1,
        "running": True,
        "process_exists": True,
        "paused": False,
        "sound_pack": "eg-oreo",
        "volume": 0.8,
        "packs": ["eg-oreo"],
        "autostart": False,
    }
    value.update(changes)
    return value


STOPPED = status(running=False, process_exists=False)
STARTING = status(running=False, process_exists=True)
PAUSED = status(paused=True)


class FakeKlicky(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        root = Path(self.dir.name)
        (root / "fake.py").write_text(FAKE, encoding="utf-8")
        self.klicky = [sys.executable, str(root / "fake.py")]
        self.state_path = root / "state.json"
        for name, value in (("FAKE_STATE", str(self.state_path)), ("XDG_RUNTIME_DIR", self.dir.name)):
            os.environ[name] = value
            self.addCleanup(os.environ.pop, name, None)
        for name in ("button", "BLOCK_BUTTON", "KLICKY_UPDATE_TERMINAL"):
            os.environ.pop(name, None)

    def set(self, current=None, **extra):
        self.state_path.write_text(json.dumps({"status": current or status(), **extra}))
        log = Path(str(self.state_path) + ".log")
        if log.exists():
            log.unlink()

    def calls(self):
        log = Path(str(self.state_path) + ".log")
        return log.read_text().splitlines() if log.exists() else []

    def current(self):
        return json.loads(self.state_path.read_text())["status"]

    def run_main(self, *argv, **env):
        for name, value in env.items():
            os.environ[name] = value
            self.addCleanup(os.environ.pop, name, None)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = block.main(list(argv), klicky=self.klicky)
        return code, out.getvalue().splitlines(), err.getvalue()


class Rendering(FakeKlicky):
    def test_states_are_distinct(self):
        expected = {
            "running": (status(), ["Klicky 80%", "K 80%"]),
            "paused": (PAUSED, ["Klicky paused", "K paused", "#E5C07B"]),
            "stopped": (STOPPED, ["Klicky off", "K off", "#888888"]),
            "starting": (STARTING, ["Klicky ...", "K ...", "#888888"]),
        }
        for name, (current, lines) in expected.items():
            with self.subTest(name):
                self.set(current)
                code, out, _ = self.run_main()
                self.assertEqual(code, 0)
                self.assertEqual(out, lines)
        self.assertEqual(len({tuple(lines) for _, lines in expected.values()}), 4)

    def test_unavailable_cases_are_errors_not_stopped(self):
        cases = {
            "missing cli": None,
            "exit status": {"mode": "fail"},
            "bad json": {"raw": "{not json"},
            "not an object": {"raw": "[1]"},
            "schema 2": {"current": status(schema_version=2)},
            "schema true": {"current": status(schema_version=True)},
            "running not bool": {"current": status(running="yes")},
            "volume high": {"current": status(volume=1.5)},
            "volume negative": {"current": status(volume=-0.1)},
            "volume huge": {"current": status(volume=10**400)},
            "volume bool": {"current": status(volume=True)},
            "volume NaN": {"raw": '{"schema_version":1,"running":true,"process_exists":true,"paused":false,"sound_pack":"a","volume":NaN}'},
            "pack missing": {"current": {k: v for k, v in status().items() if k != "sound_pack"}},
        }
        for name, case in cases.items():
            with self.subTest(name):
                klicky = self.klicky
                if case is None:
                    self.set()
                    klicky = [str(Path(self.dir.name) / "no-such-klicky")]
                else:
                    self.set(case.get("current"), **{k: v for k, v in case.items() if k != "current"})
                self.assertEqual(block.render(klicky), ("Klicky ?", "K ?", "#E06C75"))

    def test_large_stdout_is_rejected_before_the_child_exits(self):
        code = "import sys,time; sys.stdout.buffer.write(b'x' * (128 * 1024)); sys.stdout.flush(); time.sleep(30)"
        with self.assertRaisesRegex(block.Unavailable, "printed too much"):
            block.run([sys.executable, "-c", code], [], timeout=3)

    def test_large_stderr_is_discarded(self):
        code = "import sys; sys.stderr.buffer.write(b'x' * (128 * 1024)); print('ok')"
        self.assertEqual(block.run([sys.executable, "-c", code], []).strip(), b"ok")

    @unittest.skipUnless(block.fcntl, "Linux lock")
    def test_private_fallback_serializes_across_processes(self):
        root = Path(self.dir.name)
        shared = root / "shared"
        shared.mkdir()
        old_lock = shared / f"klicky-i3blocks-{os.getuid()}.lock"
        old_lock.mkdir()
        env = dict(os.environ, HOME=str(root), TMPDIR=str(shared))
        env.pop("XDG_RUNTIME_DIR", None)
        probe = """
import runpy, sys
module = runpy.run_path(sys.argv[1])
with module["_locked"](0):
    pass
"""
        command = [sys.executable, "-c", probe, str(MODULE)]
        with mock.patch.dict(os.environ, env, clear=True):
            with block._locked(0):
                blocked = subprocess.run(command, capture_output=True, env=env, timeout=5)
                self.assertNotEqual(blocked.returncode, 0)
                self.assertIn(b"another Klicky action is still running", blocked.stderr)
        free = subprocess.run(command, capture_output=True, env=env, timeout=5)
        self.assertEqual(free.returncode, 0, free.stderr)
        private = root / ".klicky-controls"
        self.assertEqual(private.stat().st_mode & 0o777, 0o700)
        (private / "klicky-i3blocks.lock").unlink()
        (private / "klicky-i3blocks.lock").symlink_to(old_lock)
        with mock.patch.dict(os.environ, env, clear=True):
            with self.assertRaisesRegex(block.Unavailable, "could not open"):
                with block._locked(0):
                    self.fail("opened a symlink")

    def test_timeout_is_an_error(self):
        self.set(mode="sleep")
        self.assertEqual(block.render(self.klicky, timeout=0.5)[0], "Klicky ?")

    def test_output_never_contains_cli_text(self):
        self.set(status(sound_pack="<b>&x\n\x1b[31m"))
        _, out, _ = self.run_main()
        self.assertEqual(out, ["Klicky 80%", "K 80%"])

    def test_script_runs_standalone_without_a_cli(self):
        env = dict(os.environ, KLICKY_BIN=str(Path(self.dir.name) / "missing"))
        done = subprocess.run(
            [sys.executable, str(MODULE)], capture_output=True, text=True, env=env, timeout=30
        )
        self.assertEqual(done.returncode, 0)
        self.assertEqual(done.stdout.splitlines()[0], "Klicky ?")

    def test_unknown_argument_is_a_usage_error(self):
        code, out, err = self.run_main("explode")
        self.assertEqual((code, out), (2, []))
        self.assertIn("usage", err)


class Updates(FakeKlicky):
    summary = (
        "Installed: 0.8.0\nLatest stable: 0.9.0\nInstallation: APT\n"
        "A newer stable release is available.\n\nReview APT availability."
    )

    def test_update_poll_only_reads_the_cached_result(self):
        self.set(PAUSED, update_summary=self.summary)
        self.assertEqual(self.run_main("updates"), (0, ["Klicky updates: check"], ""))
        self.assertEqual(self.calls(), [])
        self.assertEqual(block.check_update(self.klicky), 0)
        self.assertEqual(
            self.run_main("updates"),
            (0, ["Klicky 0.8.0: GitHub 0.9.0 available (check APT availability)"], ""),
        )
        self.assertEqual(self.calls(), ["update --check --json", "update --check"])
        self.assertTrue(self.current()["paused"])

    def test_current_error_and_corrupt_cache_are_distinct(self):
        current = self.summary.replace("0.9.0", "0.8.0").replace(
            "A newer stable release is available.",
            "This build is at or ahead of the latest stable release.",
        )
        self.set(update_summary=current)
        self.assertEqual(block.check_update(self.klicky), 0)
        self.assertEqual(block.render_updates(), "Klicky 0.8.0: current (check APT availability)")
        for options in (
            {"update_summary": "<b>malformed</b>"},
            {"mode": "update-failure"},
            {"delay": 30, "update_summary": current},
        ):
            with self.subTest(options=options):
                self.set(**options)
                self.assertEqual(block.check_update(self.klicky, timeout=0.3), 1)
                self.assertEqual(block.render_updates(), "Klicky update check failed")
        cache = Path(self.dir.name) / block.UPDATE_STATUS_FILE
        for data in (b"<b>invalid</b>\n", b"x" * 257 + b"\n", b"\xff\n", b"Klicky par"):
            cache.write_bytes(data)
            self.assertEqual(block.render_updates(), "Klicky updates unavailable")

    def test_busy_update_does_not_repeat_the_check_or_block_playback(self):
        self.set(update_summary=self.summary)
        with block._locked(0, block.UPDATE_CHECK_LOCK):
            # The first worker may be waiting for a reader before it locks the cache.
            self.assertEqual(block.check_update(self.klicky), 0)
            self.assertEqual(self.calls(), [])
            with block._locked(0, block.UPDATE_STATUS_FILE):
                self.assertEqual(block.render_updates(), "Klicky updates: checking")
            self.assertEqual(block.toggle(self.klicky), 0)
        self.assertEqual(self.calls(), ["status --json", "pause", "status --json"])

    def test_check_waits_for_a_reader_without_accepting_another_check(self):
        self.set(update_summary=self.summary)
        waiting = threading.Event()
        done = threading.Event()
        results = []
        open_lock = block._open_control_lock

        def observe_lock(name):
            if name == block.UPDATE_STATUS_FILE:
                waiting.set()
            return open_lock(name)

        def check():
            try:
                results.append(block.check_update(self.klicky))
            finally:
                done.set()

        worker = threading.Thread(target=check)
        with block._locked(0, block.UPDATE_STATUS_FILE, shared=True):
            with mock.patch.object(block, "_open_control_lock", side_effect=observe_lock):
                worker.start()
                self.addCleanup(worker.join)
                self.assertTrue(waiting.wait(5))
                self.assertFalse(done.wait(0.25))
                self.assertEqual(block.check_update(self.klicky), 0)
                self.assertEqual(self.calls(), [])
        self.assertTrue(done.wait(5))
        self.assertEqual(results, [0])
        self.assertEqual(self.calls(), ["update --check --json", "update --check"])

    def test_stuck_reader_is_reported_as_a_failure(self):
        self.set(update_summary=self.summary)
        with block._locked(0, block.UPDATE_STATUS_FILE, shared=True):
            with mock.patch.object(block, "UPDATE_CACHE_WAIT", 0):
                code, _, error = self.run_main("check-update")
        self.assertEqual(code, 1)
        self.assertIn("timed out waiting for update status", error)
        self.assertEqual(self.calls(), [])

    def test_buttons_launch_the_worker_or_the_configured_terminal(self):
        script = [sys.executable, str(MODULE)]
        with mock.patch.object(block, "_launch_detached") as launch:
            self.assertEqual(self.run_main("updates", BLOCK_BUTTON="1")[0], 0)
            launch.assert_called_once_with([*script, "check-update"])
            launch.reset_mock()
            with mock.patch.dict(os.environ, button="3", KLICKY_UPDATE_TERMINAL='foot --hold'):
                self.assertEqual(self.run_main("updates")[0], 0)
            launch.assert_called_once_with(["foot", "--hold", *script, "update"])
            launch.reset_mock()
            self.assertIn("set KLICKY_UPDATE_TERMINAL", self.run_main("updates", button="3")[2])
            self.assertEqual(self.run_main("updates", button="4")[0], 0)
            launch.assert_not_called()

    def test_update_requires_an_interactive_terminal(self):
        with mock.patch.object(block.os, "execvp") as execute:
            code, _, error = self.run_main("update")
            self.assertEqual(code, 1)
            self.assertIn("interactive terminal", error)
            execute.assert_not_called()
        self.assertEqual(self.calls(), [])


class RefreshIsReadOnly(FakeKlicky):
    def test_refresh_only_reads_status(self):
        for current in (status(), PAUSED, STOPPED, STARTING):
            self.set(current)
            self.run_main()
            self.assertEqual(self.calls(), ["status --json"])
        self.set(mode="fail")
        self.run_main()
        self.assertEqual(self.calls(), ["status --json"])

    def test_buttons_that_are_not_bound_do_nothing(self):
        for button in ("2", "3", "6", "x"):
            self.set()
            self.run_main(button=button)
            self.assertEqual(self.calls(), ["status --json"], button)


class Click(FakeKlicky):
    def test_left_click_pauses_and_the_block_shows_it(self):
        self.set()
        code, out, _ = self.run_main(button="1")
        self.assertEqual(code, 0)
        self.assertEqual(self.calls(), ["status --json", "pause", "status --json", "status --json"])
        self.assertTrue(self.current()["paused"])
        self.assertEqual(out[0], "Klicky paused")

    def test_older_i3blocks_variable_is_understood(self):
        self.set(PAUSED)
        self.run_main(BLOCK_BUTTON="1")
        self.assertFalse(self.current()["paused"])

    def test_left_click_resumes_a_paused_engine(self):
        self.set(PAUSED)
        _, out, _ = self.run_main(button="1")
        self.assertIn("resume", self.calls())
        self.assertEqual(out[0], "Klicky 80%")

    def test_click_acts_only_on_a_responsive_running_engine(self):
        for name, current in [("stopped", STOPPED), ("starting", STARTING)]:
            with self.subTest(name):
                self.set(current)
                code, out, err = self.run_main(button="1")
                self.assertEqual(code, 0)
                self.assertIn(name, err)
                self.assertEqual(self.calls(), ["status --json", "status --json"])
                self.assertEqual(out[0], "Klicky off" if name == "stopped" else "Klicky ...")

    def test_click_does_nothing_when_the_state_cannot_be_read(self):
        for extra in ({"mode": "fail"}, {"raw": "garbage"}):
            with self.subTest(extra):
                self.set(**extra)
                _, out, _ = self.run_main(button="1")
                self.assertEqual(self.calls(), ["status --json", "status --json"])
                self.assertEqual(out[0], "Klicky ?")

    def test_failed_action_is_reported_and_the_block_still_renders(self):
        self.set(mode="action_fails")
        code, _, err = self.run_main(button="1")
        self.assertEqual(code, 0)
        self.assertIn("klicky-i3blocks", err)
        self.assertEqual(self.calls()[:2], ["status --json", "pause"])

    def test_unconfirmed_change_is_reported(self):
        self.set(mode="action_noop")
        _, _, err = self.run_main(button="1")
        self.assertIn("not confirmed", err)

    def test_click_never_starts_the_engine(self):
        for current in (STOPPED, STARTING):
            self.set(current)
            self.run_main(button="1")
            self.assertFalse([c for c in self.calls() if c.split()[0] in ("start", "service")])

    def test_overlapping_clicks_do_not_both_pause(self):
        self.set(delay=0.4)
        codes = []
        threads = [threading.Thread(target=lambda: codes.append(block.toggle(self.klicky))) for _ in range(2)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(codes, [0, 0])
        self.assertFalse(self.current()["paused"])


class Wheel(FakeKlicky):
    def test_wheel_moves_volume_by_five_points(self):
        self.set()
        self.run_main(button="4")
        self.assertAlmostEqual(self.current()["volume"], 0.85)
        self.set()
        _, out, _ = self.run_main(button="5")
        self.assertAlmostEqual(self.current()["volume"], 0.75)
        self.assertEqual(out[0], "Klicky 75%")

    def test_wheel_clamps_without_running_a_command_at_the_limits(self):
        for volume, button in [(1.0, "4"), (0.0, "5")]:
            with self.subTest(button):
                self.set(status(volume=volume))
                self.run_main(button=button)
                self.assertEqual(self.calls(), ["status --json", "status --json"])

    def test_wheel_stays_within_zero_and_one_near_the_limits(self):
        self.set(status(volume=0.98))
        self.run_main(button="4")
        self.assertEqual(self.current()["volume"], 1.0)
        self.set(status(volume=0.02))
        self.run_main(button="5")
        self.assertEqual(self.current()["volume"], 0.0)

    def test_wheel_reaches_the_ends_from_a_tiny_step_away(self):
        for volume, button, want in [(0.0004, "5", 0.0), (0.999, "4", 1.0)]:
            with self.subTest(volume):
                self.set(status(volume=volume))
                self.run_main(button=button)
                self.assertEqual(self.calls(), ["status --json", f"volume {want:.2f}", "status --json", "status --json"])
                self.assertEqual(self.current()["volume"], want)

    def test_engine_exiting_during_a_volume_change_is_an_error(self):
        self.set(mode="engine_exits")
        _, out, err = self.run_main(button="4")
        self.assertIn("not confirmed", err)
        self.assertEqual(self.calls(), ["status --json", "volume 0.85", "status --json", "status --json"])
        self.assertEqual(out[0], "Klicky off")

    def test_wheel_never_resumes_a_paused_engine(self):
        self.set(PAUSED)
        self.run_main(button="4")
        self.assertTrue(self.current()["paused"])
        self.assertNotIn("resume", self.calls())

    def test_wheel_needs_a_confirmed_running_engine(self):
        for current in (STOPPED, STARTING):
            self.set(current)
            self.run_main(button="4")
            self.assertEqual(self.calls(), ["status --json", "status --json"])
        self.set(mode="fail")
        self.run_main(button="4")
        self.assertEqual(self.calls(), ["status --json", "status --json"])

    def test_overlapping_wheel_steps_do_not_lose_one(self):
        self.set(delay=0.4)
        codes = []
        threads = [
            threading.Thread(target=lambda: codes.append(block.change_volume(self.klicky, 1)))
            for _ in range(2)
        ]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(codes, [0, 0])
        self.assertAlmostEqual(self.current()["volume"], 0.9)


if __name__ == "__main__":
    unittest.main()
