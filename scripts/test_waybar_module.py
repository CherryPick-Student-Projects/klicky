#!/usr/bin/env python3
"""Checks the Waybar adapter against a scripted fake `klicky`; no Waybar or engine needed."""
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
MODULE = ROOT / "packaging/waybar/klicky_waybar.py"
spec = importlib.util.spec_from_file_location("klicky_waybar", MODULE)
waybar = importlib.util.module_from_spec(spec)
spec.loader.exec_module(waybar)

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
if cmd == ["update", "--check"]:
    time.sleep(state.get("delay", 0))
    if mode in ("fail", "update-failure"):
        sys.exit(3)
    print(state["update_summary"])
    sys.exit(0)
if cmd == ["update"]:
    input("Continue with this update route? [y/N] ")
    print("Cancelled; nothing was changed.")
    sys.exit(0)
if mode == "sleep":
    time.sleep(30)
if cmd == ["status", "--json"]:
    if mode == "fail":
        sys.exit(3)
    sys.stdout.write(state["raw"] if "raw" in state else json.dumps(state["status"]))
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
        os.environ["FAKE_STATE"] = str(self.state_path)
        self.addCleanup(os.environ.pop, "FAKE_STATE", None)
        os.environ["XDG_RUNTIME_DIR"] = self.dir.name
        self.addCleanup(os.environ.pop, "XDG_RUNTIME_DIR", None)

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

    def render(self, **kwargs):
        return waybar.render(self.klicky, **kwargs)

    def run_main(self, *argv):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = waybar.main(list(argv), klicky=self.klicky)
        return code, out.getvalue(), err.getvalue()


class Updates(FakeKlicky):
    summary = (
        "Installed: 0.8.0\nLatest stable: 0.9.0\nInstallation: APT\n"
        "A newer stable release is available."
    )

    def test_polling_is_local_and_update_states_persist(self):
        self.set(PAUSED, update_summary=self.summary)
        self.assertEqual(waybar.render_updates()["class"], "idle")
        self.assertEqual(self.calls(), [])
        self.assertEqual(self.run_main("check-update")[0], 0)
        for _ in range(2):
            self.assertEqual(waybar.render_updates()["text"],
                             "Klicky 0.8.0: GitHub 0.9.0 available (check APT availability)")
        self.assertTrue(self.current()["paused"])
        self.assertEqual(self.calls(), ["update --check --json", "update --check"])

    def test_current_and_invalid_results(self):
        current = self.summary.replace("0.9.0", "0.8.0").replace(
            "A newer stable release is available.",
            "This build is at or ahead of the latest stable release.",
        )
        self.set(update_summary=current)
        self.assertEqual(waybar.check_update(self.klicky), 0)
        self.assertEqual(waybar.render_updates()["class"], "current")
        for options in ({"update_summary": self.summary.replace("0.9.0", "<b>bad</b>")},
                        {"update_summary": self.summary, "mode": "fail"},
                        {"update_summary": self.summary, "delay": 30}):
            with self.subTest(options=options):
                self.set(**options)
                self.assertEqual(waybar.check_update(self.klicky, timeout=0.5), 1)
                self.assertEqual(waybar.render_updates()["class"], "error")

    def test_busy_check_leaves_playback_lock_available(self):
        with waybar._locked(0, waybar.UPDATE_CHECK_LOCK):
            self.assertEqual(waybar.check_update(self.klicky), 0)
            with waybar._locked(0, waybar.UPDATE_STATUS_FILE):
                self.assertEqual(waybar.render_updates()["class"], "checking")
            with waybar._locked(0):
                pass
        self.assertEqual(self.calls(), [])
        self.assertEqual(waybar.render_updates()["class"], "idle")

    def test_check_waits_for_a_reader_without_accepting_another_check(self):
        self.set(update_summary=self.summary)
        waiting = threading.Event()
        done = threading.Event()
        results = []
        open_lock = waybar._open_control_lock

        def observe_lock(name):
            if name == waybar.UPDATE_STATUS_FILE:
                waiting.set()
            return open_lock(name)

        def check():
            try:
                results.append(waybar.check_update(self.klicky))
            finally:
                done.set()

        worker = threading.Thread(target=check)
        with waybar._locked(0, waybar.UPDATE_STATUS_FILE, shared=True):
            with mock.patch.object(waybar, "_open_control_lock", side_effect=observe_lock):
                worker.start()
                self.addCleanup(worker.join)
                self.assertTrue(waiting.wait(5))
                self.assertFalse(done.wait(0.25))
                self.assertEqual(waybar.check_update(self.klicky), 0)
                self.assertEqual(self.calls(), [])
        self.assertTrue(done.wait(5))
        self.assertEqual(results, [0])
        self.assertEqual(self.calls(), ["update --check --json", "update --check"])

    def test_stuck_reader_is_reported_as_a_failure(self):
        self.set(update_summary=self.summary)
        with waybar._locked(0, waybar.UPDATE_STATUS_FILE, shared=True):
            with mock.patch.object(waybar, "UPDATE_CACHE_WAIT", 0):
                code, _, error = self.run_main("check-update")
        self.assertEqual(code, 1)
        self.assertIn("timed out waiting for update status", error)
        self.assertEqual(self.calls(), [])

    def test_terminal_handoff_requires_tty_and_uses_plain_update(self):
        with mock.patch.object(sys.stdin, "isatty", return_value=False):
            self.assertEqual(self.run_main("update")[0], 1)
        self.assertEqual(self.calls(), [])
        with mock.patch.object(sys.stdin, "isatty", return_value=True), \
             mock.patch.object(sys.stdout, "isatty", return_value=True), \
             mock.patch.object(os, "execvp", side_effect=OSError) as launch:
            with contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(waybar.open_update(self.klicky), 1)
        launch.assert_called_once_with(self.klicky[0], [*self.klicky, "update"])


class Rendering(FakeKlicky):
    def test_states_are_distinct(self):
        seen = {}
        for name, current in [
            ("running", status()),
            ("paused", PAUSED),
            ("stopped", STOPPED),
            ("starting", STARTING),
        ]:
            self.set(current)
            out = self.render()
            self.assertEqual(out["class"], name)
            self.assertEqual(out["alt"], name)
            seen[name] = out["text"]
        self.assertEqual(len(set(seen.values())), 4, seen)
        self.assertEqual(seen["running"], "Klicky 80%")

    def test_paused_playback_is_not_reported_as_running_volume(self):
        self.set(PAUSED)
        self.assertEqual(self.render()["text"], "Klicky paused")

    def test_unavailable_cases_are_errors_not_stopped(self):
        cases = {
            "missing cli": None,
            "exit status": ("mode", "fail"),
            "bad json": ("raw", "{not json"),
            "not an object": ("raw", "[1]"),
            "schema 2": ("status", status(schema_version=2)),
            "schema true": ("status", status(schema_version=True)),
            "running not bool": ("status", status(running="yes")),
            "volume high": ("status", status(volume=1.5)),
            "volume negative": ("status", status(volume=-0.1)),
            "volume huge": ("status", status(volume=10**400)),
            "volume bool": ("status", status(volume=True)),
            "volume NaN": ("raw", '{"schema_version":1,"running":true,"process_exists":true,"paused":false,"sound_pack":"a","volume":NaN}'),
            "pack missing": ("status", {k: v for k, v in status().items() if k != "sound_pack"}),
        }
        for name, case in cases.items():
            with self.subTest(name):
                self.set()
                klicky = self.klicky
                if case is None:
                    klicky = [str(Path(self.dir.name) / "no-such-klicky")]
                else:
                    key, value = case
                    self.set(**{key: value} if key != "status" else {})
                    if key == "status":
                        self.set(value)
                out = waybar.render(klicky)
                self.assertEqual(out["class"], "error", out)
                self.assertEqual(out["text"], "Klicky ?")
                self.assertNotIn("stopped", out["class"])

    def test_large_stdout_is_rejected_before_the_child_exits(self):
        code = "import sys,time; sys.stdout.buffer.write(b'x' * (128 * 1024)); sys.stdout.flush(); time.sleep(30)"
        with self.assertRaisesRegex(waybar.Unavailable, "printed too much"):
            waybar.run([sys.executable, "-c", code], [], timeout=3)

    def test_large_stderr_is_discarded(self):
        code = "import sys; sys.stderr.buffer.write(b'x' * (128 * 1024)); print('ok')"
        self.assertEqual(waybar.run([sys.executable, "-c", code], []).strip(), b"ok")

    @unittest.skipUnless(waybar.fcntl, "Linux lock")
    def test_private_fallback_serializes_across_processes(self):
        root = Path(self.dir.name)
        shared = root / "shared"
        shared.mkdir()
        old_lock = shared / f"klicky-waybar-{os.getuid()}.lock"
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
            with waybar._locked(0):
                blocked = subprocess.run(command, capture_output=True, env=env, timeout=5)
                self.assertNotEqual(blocked.returncode, 0)
                self.assertIn(b"another Klicky action is still running", blocked.stderr)
        free = subprocess.run(command, capture_output=True, env=env, timeout=5)
        self.assertEqual(free.returncode, 0, free.stderr)
        private = root / ".klicky-controls"
        self.assertEqual(private.stat().st_mode & 0o777, 0o700)
        (private / "klicky-waybar.lock").unlink()
        (private / "klicky-waybar.lock").symlink_to(old_lock)
        with mock.patch.dict(os.environ, env, clear=True):
            with self.assertRaisesRegex(waybar.Unavailable, "could not open"):
                with waybar._locked(0):
                    self.fail("opened a symlink")

    def test_timeout_is_an_error(self):
        self.set(mode="sleep")
        out = self.render(timeout=0.5)
        self.assertEqual(out["class"], "error")

    def test_output_is_one_json_line(self):
        self.set(status(sound_pack="a\nb"))
        code, out, _ = self.run_main()
        self.assertEqual(code, 0)
        self.assertEqual(out.count("\n"), 1)
        self.assertEqual(json.loads(out)["class"], "running")

    def test_pack_name_is_escaped_for_pango_and_cleaned(self):
        self.set(status(sound_pack='<b>&"x"\n\x1b[31m'))
        out = self.render()
        tooltip = out["tooltip"]
        self.assertNotIn("<b>", tooltip)
        self.assertIn("&lt;b&gt;&amp;", tooltip)
        self.assertNotIn("\x1b", tooltip)
        self.assertEqual(tooltip.count("\n"), 0)
        self.assertNotIn("<", out["text"])

    def test_long_pack_name_is_truncated(self):
        self.set(status(sound_pack="x" * 5000))
        self.assertLess(len(self.render()["tooltip"]), 300)

    def test_script_runs_standalone_without_a_cli(self):
        env = dict(os.environ, KLICKY_BIN=str(Path(self.dir.name) / "missing"))
        done = subprocess.run(
            [sys.executable, str(MODULE)], capture_output=True, text=True, env=env, timeout=30
        )
        self.assertEqual(done.returncode, 0)
        self.assertEqual(json.loads(done.stdout)["class"], "error")

    def test_unknown_argument_is_a_usage_error(self):
        code, out, err = self.run_main("explode")
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("usage", err)


class RefreshIsReadOnly(FakeKlicky):
    def test_refresh_only_reads_status(self):
        for current in (status(), PAUSED, STOPPED, STARTING):
            self.set(current)
            self.render()
            self.assertEqual(self.calls(), ["status --json"])
        self.set(mode="fail")
        self.render()
        self.assertEqual(self.calls(), ["status --json"])


class Click(FakeKlicky):
    def test_click_pauses_a_running_engine_after_a_fresh_read(self):
        self.set()
        self.assertEqual(self.run_main("toggle")[0], 0)
        self.assertEqual(self.calls(), ["status --json", "pause", "status --json"])
        self.assertTrue(self.current()["paused"])

    def test_click_resumes_a_paused_engine(self):
        self.set(PAUSED)
        self.assertEqual(self.run_main("toggle")[0], 0)
        self.assertEqual(self.calls(), ["status --json", "resume", "status --json"])
        self.assertFalse(self.current()["paused"])

    def test_click_does_nothing_unless_the_engine_is_responsive_and_running(self):
        for name, current in [("stopped", STOPPED), ("starting", STARTING)]:
            with self.subTest(name):
                self.set(current)
                code, _, err = self.run_main("toggle")
                self.assertEqual(code, 1)
                self.assertIn(name, err)
                self.assertEqual(self.calls(), ["status --json"])

    def test_click_does_nothing_when_the_state_cannot_be_read(self):
        for extra in ({"mode": "fail"}, {"raw": "garbage"}):
            with self.subTest(extra):
                self.set(**extra)
                self.assertEqual(self.run_main("toggle")[0], 1)
                self.assertEqual(self.calls(), ["status --json"])

    def test_click_reports_a_failed_action(self):
        self.set(mode="action_fails")
        code, _, err = self.run_main("toggle")
        self.assertEqual(code, 1)
        self.assertEqual(self.calls(), ["status --json", "pause"])
        self.assertIn("klicky-waybar", err)

    def test_click_reports_an_unconfirmed_change(self):
        self.set(mode="action_noop")
        code, _, err = self.run_main("toggle")
        self.assertEqual(code, 1)
        self.assertIn("not confirmed", err)

    def test_click_never_starts_the_engine(self):
        for current in (STOPPED, STARTING):
            self.set(current)
            self.run_main("toggle")
            self.assertFalse([c for c in self.calls() if c.split()[0] in ("start", "service")])


class Scroll(FakeKlicky):
    def test_scroll_moves_volume_by_five_points(self):
        self.set()
        self.assertEqual(self.run_main("up")[0], 0)
        self.assertEqual(self.calls(), ["status --json", "volume 0.85", "status --json"])
        self.assertAlmostEqual(self.current()["volume"], 0.85)
        self.set()
        self.assertEqual(self.run_main("down")[0], 0)
        self.assertAlmostEqual(self.current()["volume"], 0.75)

    def test_scroll_clamps_without_running_a_command_at_the_limits(self):
        for volume, direction in [(1.0, "up"), (0.0, "down")]:
            with self.subTest(direction):
                self.set(status(volume=volume))
                self.assertEqual(self.run_main(direction)[0], 0)
                self.assertEqual(self.calls(), ["status --json"])

    def test_scroll_stays_within_zero_and_one_near_the_limits(self):
        self.set(status(volume=0.98))
        self.run_main("up")
        self.assertEqual(self.current()["volume"], 1.0)
        self.set(status(volume=0.02))
        self.run_main("down")
        self.assertEqual(self.current()["volume"], 0.0)

    def test_scroll_reaches_the_ends_from_a_tiny_step_away(self):
        for volume, direction, want in [(0.0004, "down", 0.0), (0.999, "up", 1.0)]:
            with self.subTest(volume):
                self.set(status(volume=volume))
                self.assertEqual(self.run_main(direction)[0], 0)
                self.assertEqual(self.calls(), ["status --json", f"volume {want:.2f}", "status --json"])
                self.assertEqual(self.current()["volume"], want)

    def test_engine_exiting_during_a_volume_change_is_an_error(self):
        self.set(mode="engine_exits")
        code, _, err = self.run_main("up")
        self.assertEqual(code, 1)
        self.assertIn("not confirmed", err)
        self.assertEqual(self.calls(), ["status --json", "volume 0.85", "status --json"])
        self.assertFalse(self.current()["running"])

    def test_scroll_never_resumes_a_paused_engine(self):
        self.set(PAUSED)
        self.assertEqual(self.run_main("up")[0], 0)
        self.assertTrue(self.current()["paused"])
        self.assertNotIn("resume", self.calls())

    def test_scroll_needs_a_confirmed_running_engine(self):
        for name, current in [("stopped", STOPPED), ("starting", STARTING)]:
            with self.subTest(name):
                self.set(current)
                self.assertEqual(self.run_main("up")[0], 1)
                self.assertEqual(self.calls(), ["status --json"])
        self.set(mode="fail")
        self.assertEqual(self.run_main("up")[0], 1)
        self.assertEqual(self.calls(), ["status --json"])

    def test_overlapping_scrolls_do_not_lose_a_step(self):
        self.set(delay=0.4)
        codes = []
        threads = [
            threading.Thread(target=lambda: codes.append(waybar.change_volume(self.klicky, 1)))
            for _ in range(2)
        ]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(codes, [0, 0])
        self.assertAlmostEqual(self.current()["volume"], 0.9)

    def test_overlapping_clicks_do_not_both_pause(self):
        self.set(delay=0.4)
        codes = []
        threads = [threading.Thread(target=lambda: codes.append(waybar.toggle(self.klicky))) for _ in range(2)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(codes, [0, 0])
        self.assertFalse(self.current()["paused"])

    def test_scroll_reports_a_failed_action(self):
        self.set(mode="action_fails")
        self.assertEqual(self.run_main("down")[0], 1)


if __name__ == "__main__":
    unittest.main()
