"""Regression checks for tracker rendering, assignment history and publication."""
import importlib.util
import json
import subprocess
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest.mock import Mock, patch

SPEC = importlib.util.spec_from_file_location(
    "contributor_tracker", Path(__file__).with_name("update-contributor-tracker.py")
)
tracker = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tracker)


def issue(number, labels=(), assignees=(), **extra):
    return {
        "number": number,
        "title": f"Task {number}",
        "body": "A task description.",
        "state": "open",
        "labels": [{"name": name} for name in labels],
        "assignees": [{"login": login} for login in assignees],
        **extra,
    }


def group(rendered, name, count):
    return rendered.split(
        f"<summary><strong>{name} ({count})</strong></summary>", 1
    )[1].split("</details>", 1)[0]


class TrackerTextTests(unittest.TestCase):
    def test_key_names_survive_in_the_rendered_row(self):
        body = "x" * 132 + " Try `klicky <Tab>` and `klicky help <Tab>`. More text follows."
        rendered = tracker.render([issue(478, [], body=body)], [])
        self.assertIn(
            "Try &#96;klicky &lt;Tab&gt;&#96; and &#96;klicky help &lt;Tab&gt;&#96;.",
            rendered,
        )

    def test_description_limit_does_not_split_an_entity(self):
        self.assertEqual(tracker.description("x" * 176 + "|more"), "x" * 176 + "&#124;...")

    def test_code_stays_escaped_and_surrounding_markup_is_removed(self):
        body = "<b>Use</b> ``cmd ` <DIRECTORY> | @name`` <!-- hidden --> <i>here</i>"
        self.assertEqual(
            tracker.description(body),
            "Use &#96;&#96;cmd &#96; &lt;DIRECTORY&gt; &#124; @\u200bname&#96;&#96; here",
        )

    def test_backticks_in_html_attributes_do_not_open_code_spans(self):
        body = '<a title="try `x > y`">See</a> `<Tab>`'
        self.assertEqual(tracker.description(body), "See &#96;&lt;Tab&gt;&#96;")

    def test_code_closes_inside_apparent_attribute(self):
        body = 'Use `<a href="`"> <b>outside</b> and `<Tab>`'
        self.assertEqual(
            tracker.description(body),
            'Use &#96;&lt;a href="&#96;"&gt; outside and &#96;&lt;Tab&gt;&#96;',
        )

    def test_title_comments_and_unclosed_quotes(self):
        for title in ("<!-- don't --> Fix parser", "<b title='x> Fix parser"):
            with self.subTest(title=title):
                self.assertEqual(tracker.text(title), "Fix parser")

    def test_literal_comment_in_code(self):
        value = "Use `<!-- x -->` <!-- hidden --> here"
        expected = "Use &#96;&lt;!-- x --&gt;&#96; here"
        self.assertEqual(tracker.text(value), expected)
        self.assertEqual(tracker.description(value), expected)

    def test_soft_wrapped_code_preserves_literal_comment(self):
        body = "Use `example\n<!-- literal -->\n<Tab>` then continue."
        self.assertEqual(
            tracker.description(body),
            "Use &#96;example &lt;!-- literal --&gt; &lt;Tab&gt;&#96; then continue.",
        )

    def test_comments_and_fences_do_not_open_each_other(self):
        body = "Before\n<!-- hidden\n```\n-->\n~~~text\n<!-- hidden\n~~~\nVisible text."
        for newline in ("\n", "\r\n", "\r"):
            self.assertEqual(tracker.description(body.replace("\n", newline)), "Before Visible text.")

    def test_multiline_comment_after_literal_comment(self):
        body = "Use `<!-- x -->` <!-- don't\nshow this --> here"
        self.assertEqual(tracker.description(body), "Use &#96;&lt;!-- x --&gt;&#96; here")

    def test_unmatched_delimiter_does_not_hide_later_code(self):
        self.assertEqual(
            tracker.text("`` <b>Try</b> `<Tab>` <br>"),
            "&#96;&#96; Try &#96;&lt;Tab&gt;&#96;",
        )


class TrackerGroupingTests(unittest.TestCase):
    def test_planning_and_blocked_have_disjoint_sections(self):
        rendered = tracker.render([
            issue(1, ["planning", "help wanted"]),
            issue(2, ["blocked", "good first issue"]),
            issue(3, ["planning", "blocked", "help wanted"]),
            issue(4, ["reserved-for-me"]),
            issue(5, ["good first issue"]),
            issue(6, ["help wanted"]),
            issue(7),
            issue(8, ["blocked", "planning"], ["maintainer"]),
            issue(9, ["blocked"], state="closed"),
            issue(tracker.TRACKER, ["planning"]),
            issue(10, ["blocked"], pull_request={"url": "example"}),
        ], [])
        self.assertIn("**8 open issues** · **1 assigned** · **1 unassigned first-contribution tasks**", rendered)
        planning = group(rendered, "Planning and reserved work", 2)
        blocked = group(rendered, "Blocked and external dependencies", 2)
        self.assertIn("[#1 Task 1]", planning)
        self.assertIn("[#4 Task 4]", planning)
        self.assertIn("[#2 Task 2]", blocked)
        self.assertIn("[#3 Task 3]", blocked)
        for number in range(1, 9):
            self.assertEqual(rendered.count(f"[#{number} Task {number}]"), 1)
        self.assertIn("[#8 Task 8]", group(rendered, "Assigned issues", 1))
        self.assertIn("[#5 Task 5]", group(rendered, "Available first contributions", 1))
        self.assertIn("[#6 Task 6]", group(rendered, "More available work", 1))
        self.assertIn("[#7 Task 7]", group(rendered, "Other open issues", 1))
        for number in (9, 10, tracker.TRACKER):
            self.assertNotIn(f"[#{number} Task {number}]", rendered)

    def test_empty_sections_are_shown_separately(self):
        rendered = tracker.render([], [])
        for name in ("Planning and reserved work", "Blocked and external dependencies"):
            self.assertIn("None currently.", group(rendered, name, 0))
        self.assertNotIn("Planning, blocked and external dependencies", rendered)


NOW = datetime(2026, 12, 28, 12, tzinfo=timezone.utc)
USER = {"id": 17, "login": "sam"}


def event(hours, action="assigned", person=USER, number=1):
    return {
        "id": number, "event": action, "assignee": person,
        "created_at": (NOW - timedelta(hours=hours)).isoformat(),
    }


class AssignmentTests(unittest.TestCase):
    def test_completed_half_days(self):
        for hours, expected in (
            (0, "Less than 0.5 days"), (11.999, "Less than 0.5 days"),
            (12, "0.5 days"), (24, "1 day"), (40, "1.5 days"),
            (72, "3 days"), (24012, "1000.5 days"),
        ):
            with self.subTest(hours=hours):
                self.assertEqual(tracker.assignment_age(USER, [event(hours)], NOW), expected)

    def test_self_assignment_counts_from_assignment_time(self):
        history = [dict(event(24), actor=USER)]
        self.assertEqual(tracker.assignment_age(USER, history, NOW), "1 day")

    def test_future_assignment_is_unknown_until_next_snapshot(self):
        history = [event(48), event(2, "unassigned", number=2), event(-1, number=3)]
        self.assertEqual(tracker.assignment_age(USER, history, NOW), "Unknown")
        self.assertEqual(tracker.assignment_age(USER, history, NOW + timedelta(hours=13)), "0.5 days")

    def test_current_period_uses_ids_and_event_order(self):
        old_login = {"id": 17, "login": "previous"}
        history = [event(100), event(40, "unassigned", number=2)]
        self.assertEqual(tracker.assignment_age(USER, history, NOW), "Unknown")
        history += [
            dict(event(40, person=old_login, number=3), actor=old_login),
            event(10, "assigned", number=4), event(8, "edited"),
            event(7, "unassigned", {"id": 18, "login": "sam"}),
        ]
        self.assertEqual(tracker.assignment_age(USER, reversed(history), NOW), "1.5 days")

    def test_maintainer_assigning_someone_else_does_not_become_assignee(self):
        maintainer = {"id": 42, "login": "maintainer"}
        history = [dict(event(36), actor=maintainer)]
        self.assertEqual(tracker.assignment_age(USER, history, NOW), "1.5 days")
        self.assertEqual(tracker.assignment_age(maintainer, history, NOW), "Unknown")

    def test_unavailable_or_unusable_history(self):
        for history in ([], [event(24, person=None)], [event(24, person={"id": 99})],
                        [dict(event(24), created_at=None)], [dict(event(24), created_at="bad")],
                        [dict(event(24), created_at="2026-12-20T00:00:00")]):
            with self.subTest(history=history):
                self.assertEqual(tracker.assignment_age(USER, history, NOW), "Unknown")
        self.assertEqual(tracker.people([None]), "Deleted account")

    def test_only_assigned_table_gets_ages(self):
        items = [issue(1, assignees=["Sam", "lee"]), issue(2), issue(3, assignees=["jo"])]
        histories = {1: [event(24), event(12, person={"login": "lee"})]}
        output = tracker.render(items, [], histories=histories, now=NOW)
        self.assertEqual(output.count("| Assigned for |"), 1)
        assigned = group(output, "Assigned issues", 2)
        self.assertIn("| Assigned to | Assigned for |", assigned)
        self.assertIn("| Sam: 1 day; lee: 0.5 days |", assigned)
        self.assertIn("| Unknown |", assigned)
        self.assertNotIn("Assigned for", group(output, "Other open issues", 1))

    def test_snapshot_follows_issue_state_when_a_pull_leaves_the_open_lists(self):
        task = issue(1, assignees=["sam"])
        pull = {"number": 5, "state": "open", "title": "Part of #1", "user": USER}
        # The open-only endpoints omit merged PRs. A partial merge leaves
        # the issue in the next snapshot, while a closing merge removes it.
        with patch.object(tracker, "api", side_effect=[
            [task, issue(5, pull_request={"url": "example"})], [pull], [event(24)],
            [task], [], [event(24)],
            [], [],
        ]) as api:
            before = tracker.snapshot(NOW)
            partial = tracker.snapshot(NOW)
            closed = tracker.snapshot(NOW)
        self.assertIn("[#5 Part of #1]", group(before, "Open pull requests", 1))
        self.assertIn("[#1 Task 1]", group(partial, "Assigned issues", 1))
        self.assertIn("None currently.", group(partial, "Open pull requests", 0))
        self.assertNotIn("[#1 Task 1]", closed)
        self.assertEqual(api.call_count, 8)
        for call in api.call_args_list:
            if "/events?" not in call.args[0]:
                self.assertIn("state=open", call.args[0])

    def test_one_paginated_history_per_assigned_open_issue(self):
        items = [
            issue(1, assignees=["sam", "lee"]), issue(2),
            issue(3, assignees=["sam"], state="closed"),
            issue(4, assignees=["sam"], pull_request={"url": "example"}),
            issue(tracker.TRACKER, assignees=["sam"]),
        ]
        with patch.object(tracker, "api", side_effect=[
            items, [{"number": 6, "state": "closed"}], [event(72)] + [event(2, "edited")] * 99,
            [event(20, "unassigned"), event(12), event(24, person={"login": "lee"})],
        ]) as api:
            output = tracker.snapshot(NOW)
        self.assertIn("sam: 0.5 days; lee: 1 day", output)
        self.assertNotIn("[#3 Task 3]", output)
        self.assertEqual(api.call_count, 4)
        self.assertEqual([call.args[0] for call in api.call_args_list[2:]], [
            f"repos/{tracker.REPOSITORY}/issues/1/events?per_page=100&page={n}" for n in (1, 2)
        ])

    def test_invalid_event_page_is_not_empty_history(self):
        with (
            patch.object(
                tracker,
                "api",
                side_effect=[
                    [issue(1, assignees=["sam"])],
                    [],
                    {"message": "rate limit exceeded"},
                ],
            ),
            self.assertRaisesRegex(RuntimeError, "issues/1/events"),
        ):
            tracker.snapshot(NOW)

    @patch.object(tracker, "MAX_SNAPSHOT_REQUESTS", 3)
    def test_request_budget_rejects_incomplete_snapshot(self):
        with (
            patch.object(tracker, "api", return_value=[{}] * 100) as api,
            self.assertRaisesRegex(RuntimeError, "budget"),
        ):
            tracker.snapshot(NOW)
        self.assertEqual(api.call_count, 3)

    @patch("builtins.print")
    def test_publish_only_when_the_displayed_age_changes(self, _print):
        items = [issue(1, assignees=["sam"])]
        events = [event(13)]
        original = tracker.render(items, [], histories={1: events}, now=NOW)
        body = "intro\n" + original + "\nfooter"
        for hours, calls in ((1, 4), (11, 6)):
            with (
                self.subTest(hours=hours),
                patch("sys.argv", ["tracker", "--publish"]),
                patch.object(tracker, "datetime", wraps=datetime) as clock,
                patch.object(
                    tracker, "api", side_effect=[items, [], events, {"body": body}, {"body": body}, {}]
                ) as api,
            ):
                clock.now.return_value = NOW + timedelta(hours=hours)
                tracker.main()
                clock.now.assert_called_once_with(timezone.utc)
                self.assertEqual(api.call_count, calls)
                if calls == 6:
                    api.assert_called_with(
                        f"repos/{tracker.REPOSITORY}/issues/{tracker.TRACKER}",
                        {"body": body.replace("0.5 days", "1 day")},
                    )

    def test_intervening_edit_aborts_without_patch(self):
        original = f"intro\n{tracker.START}old{tracker.END}\nfooter"
        with (
            patch("sys.argv", ["tracker", "--publish"]),
            patch.object(tracker, "snapshot", return_value=tracker.render([], [])),
            patch.object(tracker, "api", side_effect=[
                {"body": original}, {"body": original + " edited"},
            ]) as api,
            self.assertRaisesRegex(RuntimeError, "body changed"),
        ):
            tracker.main()
        self.assertEqual(api.call_count, 2)
        for call in api.call_args_list:
            self.assertEqual(call.args, (f"repos/{tracker.REPOSITORY}/issues/{tracker.TRACKER}",))

    def test_deadline_limits_request_timeout_and_prevents_publication(self):
        with (
            patch("sys.argv", ["tracker", "--publish"]),
            patch.object(tracker, "SNAPSHOT_SECONDS", 30),
            patch.object(tracker.time, "monotonic", side_effect=[0, 0, 19, 30]),
            patch.object(tracker, "api", side_effect=[[issue(1, assignees=["sam"])], []]) as api,
            self.assertRaisesRegex(RuntimeError, "deadline"),
        ):
            tracker.main()
        self.assertEqual([call.kwargs["timeout"] for call in api.call_args_list], [20, 11])

    def test_overlapping_pages_abort_before_publication(self):
        page = [issue(n) for n in range(1, 101)]
        with (
            patch("sys.argv", ["tracker", "--publish"]),
            patch.object(tracker, "api", side_effect=[page, [page[-1]]]) as api,
            self.assertRaisesRegex(RuntimeError, "Duplicate entry in open issues"),
        ):
            tracker.main()
        self.assertEqual(api.call_count, 2)

    def test_closure_between_pages_skips_a_row_without_a_duplicate(self):
        # Start with 101 rows. Closing #1 moves #101 onto page one before
        # page two is read. Both scans return 100 distinct but different IDs.
        rows = [issue(n) for n in range(1, 102)]
        for resource in ("issues", "pulls"):
            prefix = [] if resource == "issues" else [[]]
            with (
                self.subTest(resource=resource),
                patch("sys.argv", ["tracker", "--publish"]),
                patch.object(tracker, "api", side_effect=prefix + [rows[:100], [], rows[1:], []]) as api,
                self.assertRaisesRegex(RuntimeError, f"Open {resource} changed"),
            ):
                tracker.main()
            self.assertTrue(all(len(call.args) == 1 for call in api.call_args_list))

    def test_stable_multipage_list_reads_assignment_history_once(self):
        rows = [issue(n) for n in range(1, 101)]
        last = [issue(101, assignees=["sam"])]
        with patch.object(tracker, "api", side_effect=[rows, last, rows, last, [], [event(24)]]) as api:
            output = tracker.snapshot(NOW)
        self.assertIn("[#101 Task 101]", group(output, "Assigned issues", 1))
        self.assertEqual(api.call_count, 6)
        self.assertIn("issues/101/events", api.call_args.args[0])

    def test_reconciliation_preserves_capacity_for_147_histories(self):
        # Two issue pages + one pull page + 147 histories fill the primary budget.
        rows = [issue(n, assignees=["sam"]) for n in range(1, 148)]
        scans = [rows[:100], rows[100:]] * 2
        with patch.object(tracker, "api", side_effect=scans + [[]] + [[event(24)]] * 147) as api:
            output = tracker.snapshot(NOW)
        self.assertIn("[#147 Task 147]", group(output, "Assigned issues", 147))
        self.assertEqual(api.call_count, 152)
        self.assertEqual(len({call.args[0] for call in api.call_args_list[5:]}), 147)

    def test_reconciliation_stops_if_list_needs_an_extra_page(self):
        page = [issue(n) for n in range(1, 101)]
        extra = [issue(n) for n in range(101, 201)]
        with (
            patch("sys.argv", ["tracker", "--publish"]),
            patch.object(tracker, "api", side_effect=[page, [], page, extra]) as api,
            self.assertRaisesRegex(RuntimeError, "grew during reconciliation"),
        ):
            tracker.main()
        self.assertEqual(api.call_count, 4)

    def test_reconciliation_obeys_original_deadline(self):
        page = [issue(n) for n in range(1, 101)]
        with (
            patch.object(tracker.time, "monotonic", side_effect=[0, 0, 1, 149, 150]),
            patch.object(tracker, "api", side_effect=[page, [], page]) as api,
            self.assertRaisesRegex(RuntimeError, "deadline"),
        ):
            tracker.snapshot(NOW)
        self.assertEqual(api.call_args.kwargs["timeout"], 1)

    def test_api_failure_preserves_status_without_raw_diagnostics(self):
        failure = subprocess.CalledProcessError(
            1, "gh", stderr="gh: API rate limit exceeded (HTTP 403) token=private-value"
        )
        with patch.object(subprocess, "run", side_effect=failure), self.assertRaises(RuntimeError) as caught:
            tracker.api("issues/1/events")
        message = str(caught.exception)
        self.assertIn("HTTP 403", message)
        self.assertIn("rate limited", message)
        self.assertNotIn("private-value", message)

    def test_failed_event_read_never_reaches_publication(self):
        for failure in (
            subprocess.TimeoutExpired("gh", 20),
            subprocess.CalledProcessError(1, "gh"),
        ):
            with (
                self.subTest(failure=failure),
                patch("sys.argv", ["tracker", "--publish"]),
                patch.object(
                    subprocess,
                    "run",
                    side_effect=[
                        Mock(stdout=json.dumps([issue(1, assignees=["sam"])])),
                        Mock(stdout="[]"),
                        failure,
                    ],
                ) as run,
            ):
                with self.assertRaisesRegex(RuntimeError, "issues/1/events"):
                    tracker.main()
                self.assertEqual(run.call_count, 3)
                for call in run.call_args_list:
                    self.assertNotIn("PATCH", call.args[0])
                    self.assertGreater(call.kwargs["timeout"], 0)


if __name__ == "__main__":
    unittest.main()
