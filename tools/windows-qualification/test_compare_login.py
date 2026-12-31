import json
import tempfile
import unittest
from pathlib import Path

from compare_login import compare


class LoginComparison(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.trial = dict(
            schema_version=1, condition="idle", route="shortcut",
            windows_version="test", cli_sha256="a"*64, desktop_sha256="b"*64,
            poll_wait_ms=1000, observation_seconds=180,
            sign_in_utc="2026-01-01T00:00:00Z",
            explorer_started_utc="2026-01-01T00:00:01Z",
            collector_started_utc="2026-01-01T00:00:02.0000000+00:00",
            collector_finished_utc="2026-01-01T00:03:02Z",
            first_observed_desktop_started_utc="2026-01-01T00:00:03Z",
            first_diagnostics_reply_utc="2026-01-01T00:00:04Z",
            first_observed_windows_audio_service_running_utc=None,
            max_observed_concurrent_desktop_processes=1, verified_instance_count=1,
            first_engine_ready=dict(
                prior_not_ready_request_started_utc="2026-01-01T00:00:03Z",
                request_started_utc="2026-01-01T00:00:05Z",
                observed_utc="2026-01-01T00:00:06Z",
            ),
        )

    def report(self, *trials, baseline="sign_in_utc"):
        paths = []
        for i, trial in enumerate(trials):
            path = self.root / f"{i}.json"
            path.write_text(json.dumps(trial), encoding="utf-8")
            paths.append(path)
        return compare(paths, baseline)

    def test_groups_and_bounds(self):
        other = dict(self.trial, route="logon-task", condition="loaded",
                     first_engine_ready=None, max_observed_concurrent_desktop_processes=2)
        other = json.loads(json.dumps(other).replace("2026-01-01", "2026-01-02"))
        result = self.report(self.trial, other)
        times = result["idle"]["shortcut"]["seconds"]
        self.assertEqual(times["ready"]["median"], 6)
        self.assertEqual(times["bound_width"]["median"], 3)
        self.assertEqual(result["idle"]["logon-task"]["trials"], 0)
        task = result["loaded"]["logon-task"]
        self.assertEqual(task["not_ready_by_end"], 1)
        self.assertEqual(task["overlap"], 1)
        self.assertEqual(task["seconds"]["ready"], {"n": 0})
        self.assertNotIn("a"*64, json.dumps(result))

    def test_upper_only_and_explorer(self):
        self.trial["first_engine_ready"]["prior_not_ready_request_started_utc"] = None
        row = self.report(self.trial, baseline="explorer_started_utc")["idle"]["shortcut"]
        self.assertEqual(row["upper_only"], 1)
        self.assertEqual(row["seconds"]["ready"]["median"], 5)
        self.assertEqual(row["seconds"]["bound_width"], {"n": 0})

    def test_reject_invalid_inputs(self):
        for change, reason in [({}, "repeated"), ({"poll_wait_ms": 500}, "mismatched"),
                               ({"sign_in_utc": None}, "missing timestamp")]:
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, reason):
                self.report(self.trial, dict(self.trial, **change))

    def test_reject_non_integer_or_unsupported_schema_versions(self):
        for version in (True, False, 1.0, 2.0, "1", "2", None, 0, 3):
            trial = dict(self.trial, schema_version=version, explorer_status="single_observed")
            with self.subTest(version=version), self.assertRaisesRegex(ValueError, "unsupported schema"):
                self.report(trial)

    def test_reject_reversed_bounds(self):
        self.trial["first_engine_ready"]["prior_not_ready_request_started_utc"] = "2026-01-01T00:00:07Z"
        with self.assertRaisesRegex(ValueError, "bounds"):
            self.report(self.trial)

    def test_five_sessions_with_distinct_observation_times(self):
        trials = []
        for day in range(1, 6):
            trial = json.loads(json.dumps(self.trial).replace("2026-01-01", f"2026-01-{day:02}"))
            trial["first_engine_ready"]["observed_utc"] = f"2026-01-{day:02}T00:00:0{day+4}Z"
            trials.append(trial)
        row = self.report(*trials)["idle"]["shortcut"]
        self.assertFalse(row["fewer_than_five_ready"])
        self.assertEqual(row["seconds"]["ready"], {"n": 5, "median": 7, "min": 5, "max": 9})

    def test_new_collector_tracks_explorer_starting_after_collector(self):
        self.trial.update(schema_version=2, explorer_status="single_observed",
                          explorer_started_utc="2026-01-01T00:00:03Z")
        result = self.report(self.trial)
        self.assertEqual(result["collector_schema_version"], 2)
        self.assertEqual(result["idle"]["shortcut"]["seconds"]["ready"]["median"], 6)
        with self.assertRaisesRegex(ValueError, "clock order"):
            self.report(self.trial, baseline="explorer_started_utc")

    def test_explorer_ambiguity_is_reported_and_blocks_explorer_baseline(self):
        for status in ("unstable", "not_observed"):
            with self.subTest(status=status):
                trial = dict(self.trial, schema_version=2, explorer_status=status,
                             explorer_started_utc=None)
                row = self.report(trial)["idle"]["shortcut"]
                self.assertEqual(row["explorer_" + status], 1)
                with self.assertRaisesRegex(ValueError, "Explorer baseline unavailable"):
                    self.report(trial, baseline="explorer_started_utc")

    def test_reject_invalid_new_explorer_metadata_and_mixed_schemas(self):
        current = dict(self.trial, schema_version=2, explorer_status="single_observed")
        for change in ({"explorer_status": "unknown"},
                       {"explorer_status": "unstable"},
                       {"explorer_started_utc": "2025-12-31T23:59:59Z"},
                       {"explorer_started_utc": "2026-01-01T00:04:00Z"}):
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "Explorer"):
                self.report(dict(current, **change))
        with self.assertRaisesRegex(ValueError, "mismatched collector schema"):
            self.report(self.trial, current)

    def test_unstable_shell_or_missing_shell_blocks_route_difference(self):
        trials = []
        for day in range(1, 11):
            trial = json.loads(json.dumps(self.trial).replace("2026-01-01", f"2026-01-{day:02}"))
            trial.update(schema_version=2, explorer_status="single_observed")
            if day % 2 == 0:
                trial["route"] = "logon-task"
                trial["first_engine_ready"]["observed_utc"] = f"2026-01-{day:02}T00:00:05Z"
            trials.append(trial)
        self.assertIsNotNone(self.report(*trials)["idle"]["shortcut_minus_task_seconds"])
        for status in ("unstable", "not_observed"):
            trials[0].update(explorer_status=status, explorer_started_utc=None)
            self.assertIsNone(self.report(*trials)["idle"]["shortcut_minus_task_seconds"])

    def test_legacy_trials_retain_summaries_but_never_route_delta(self):
        trials = []
        for day in range(1, 11):
            trial = json.loads(json.dumps(self.trial).replace("2026-01-01", f"2026-01-{day:02}"))
            if day % 2 == 0:
                trial["route"] = "logon-task"
                trial["first_engine_ready"]["observed_utc"] = f"2026-01-{day:02}T00:00:05Z"
            trials.append(trial)
        for baseline, shortcut_median, task_median in (
                ("sign_in_utc", 6, 5), ("explorer_started_utc", 5, 4)):
            with self.subTest(baseline=baseline):
                report = self.report(*trials, baseline=baseline)
                self.assertEqual(report["collector_schema_version"], 1)
                idle = report["idle"]
                self.assertEqual(idle["shortcut"]["seconds"]["ready"]["median"], shortcut_median)
                self.assertEqual(idle["logon-task"]["seconds"]["ready"]["median"], task_median)
                self.assertIsNone(idle["shortcut_minus_task_seconds"])

    def test_difference_respects_uncertainty_and_missing_observations(self):
        trials = []
        for day in range(1, 11):
            trial = json.loads(json.dumps(self.trial).replace("2026-01-01", f"2026-01-{day:02}"))
            trial.update(schema_version=2, explorer_status="single_observed")
            if day % 2 == 0:
                trial["route"] = "logon-task"
                trial["first_engine_ready"]["observed_utc"] = f"2026-01-{day:02}T00:00:05Z"
            trials.append(trial)

        def delta():
            return self.report(*trials)["idle"]["shortcut_minus_task_seconds"]

        self.assertEqual(delta(), {"observed_median_difference": 1, "lower": -2, "upper": 3})
        trials[0]["first_engine_ready"]["prior_not_ready_request_started_utc"] = None
        self.assertIsNone(delta()["lower"])
        trials[0]["verified_instance_count"] = 2
        self.assertIsNone(delta())
        trials[0]["verified_instance_count"] = 1
        trials[0]["first_engine_ready"] = None
        self.assertIsNone(delta())
