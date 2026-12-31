"""Summarize local login-readiness.ps1 trials without exposing machine identifiers."""

import argparse
import json
from datetime import datetime
from pathlib import Path
from statistics import median

ROUTES = ("shortcut", "logon-task")
CONDITIONS = ("idle", "loaded")
MATCH = ("schema_version", "windows_version", "cli_sha256", "desktop_sha256", "poll_wait_ms", "observation_seconds")


def timestamp(value):
    if not isinstance(value, str):
        raise ValueError("missing timestamp")
    moment = datetime.fromisoformat(value.replace("Z", "+00:00"))
    if moment.tzinfo is None:
        raise ValueError("timestamp requires a time zone")
    return moment


def measure(trial, baseline):
    explorer_status = "legacy"
    if trial["schema_version"] == 2:
        explorer_status = trial["explorer_status"]
    if trial["schema_version"] == 2 and explorer_status not in ("single_observed", "not_observed", "unstable"):
        raise ValueError("invalid Explorer observation status")
    if explorer_status == "single_observed":
        timestamp(trial["explorer_started_utc"])
    elif explorer_status != "legacy" and trial["explorer_started_utc"] is not None:
        raise ValueError("inconsistent Explorer baseline")
    if baseline == "explorer_started_utc" and explorer_status in ("not_observed", "unstable"):
        raise ValueError("Explorer baseline unavailable; inspect trial and use independent sign-in time if recorded")
    origin = timestamp(trial[baseline])
    start = timestamp(trial["collector_started_utc"])
    end = timestamp(trial["collector_finished_utc"])
    if not origin <= start <= end:
        raise ValueError("check baseline and collector clock order")

    def seconds(moment):
        return (moment - origin).total_seconds()

    def event(key, earliest=start):
        if trial[key] is None:
            return None
        moment = timestamp(trial[key])
        if not earliest <= moment <= end:
            raise ValueError(f"out of range: {key}")
        return seconds(moment)

    if explorer_status == "single_observed":
        explorer = timestamp(trial["explorer_started_utc"])
        if explorer > end or (baseline == "sign_in_utc" and explorer < origin):
            raise ValueError("Explorer start outside trial session")
    row = {
        "explorer_status": explorer_status,
        "collector": seconds(start),
        "desktop": event("first_observed_desktop_started_utc", origin),
        "reply": event("first_diagnostics_reply_utc"),
        "audio_service": event("first_observed_windows_audio_service_running_utc"),
        "ready": None,
        "lower": None,
        "bound_width": None,
        "overlap": trial["max_observed_concurrent_desktop_processes"] > 1,
        "multiple_instances": trial["verified_instance_count"] > 1,
    }
    ready = trial["first_engine_ready"]
    if ready is not None:
        request = timestamp(ready["request_started_utc"])
        observed = timestamp(ready["observed_utc"])
        if not start <= request <= observed <= end or row["reply"] is None or row["reply"] > seconds(observed):
            raise ValueError("inconsistent ready observation")
        row["ready"] = seconds(observed)
        lower = ready["prior_not_ready_request_started_utc"]
        if lower is not None:
            prior = timestamp(lower)
            if not start <= prior <= request:
                raise ValueError("inconsistent readiness bounds")
            row["lower"] = seconds(prior)
            row["bound_width"] = (observed - prior).total_seconds()
    return row


def summarize(rows):
    def stats(key):
        values = [r[key] for r in rows if r[key] is not None]
        if not values:
            return {"n": 0}
        return {"n": len(values), "median": median(values), "min": min(values), "max": max(values)}

    return {
        "trials": len(rows),
        "fewer_than_five_ready": sum(r["ready"] is not None for r in rows) < 5,
        "not_ready_by_end": sum(r["ready"] is None for r in rows),
        "upper_only": sum(r["ready"] is not None and r["bound_width"] is None for r in rows),
        "overlap": sum(r["overlap"] for r in rows),
        "multiple_instances": sum(r["multiple_instances"] for r in rows),
        "explorer_not_observed": sum(r["explorer_status"] == "not_observed" for r in rows),
        "explorer_unstable": sum(r["explorer_status"] == "unstable" for r in rows),
        "seconds": {k: stats(k) for k in ("collector", "desktop", "reply", "audio_service", "ready", "bound_width")},
    }


def compare(paths, baseline):
    groups = {(c, r): [] for c in CONDITIONS for r in ROUTES}
    identity = None
    sessions = set()
    for path in paths:
        try:
            trial = json.loads(path.read_text(encoding="utf-8-sig"))
            if type(trial["schema_version"]) is not int or trial["schema_version"] not in (1, 2):
                raise ValueError("unsupported schema")
            current = tuple(trial[k] for k in MATCH)
            if not all(current) or (identity is not None and current != identity):
                raise ValueError("missing or mismatched collector schema, Windows version, binaries or polling settings")
            identity = current
            row = measure(trial, baseline)
            session = timestamp(trial[baseline])
            if session in sessions:
                raise ValueError("repeated session baseline")
            sessions.add(session)
            key = (trial["condition"].lower(), trial["route"].lower())
            groups[key].append(row)
        except (KeyError, ValueError, TypeError, AttributeError) as error:
            raise ValueError(f"{path.name}: invalid trial ({error})") from error
    if not sessions:
        raise ValueError("no JSON trials found")
    report = {"baseline": baseline, "collector_schema_version": identity[0]}
    for condition in CONDITIONS:
        shortcut, task = (groups[condition, route] for route in ROUTES)
        report[condition] = {
            "shortcut": summarize(shortcut),
            "logon-task": summarize(task),
            "shortcut_minus_task_seconds": difference(shortcut, task),
        }
    return report


def difference(shortcut, task):
    """Bound the difference of sample medians, without pairing unrelated sessions."""
    if len(shortcut) != len(task) or len(task) < 5:
        return None
    if any(r["ready"] is None or r["overlap"] or r["multiple_instances"]
           or r["explorer_status"] != "single_observed"
           for r in shortcut + task):
        return None

    def lower(rows):
        if any(r["lower"] is None for r in rows):
            return None
        return median(r["lower"] for r in rows)

    shortcut_upper = median(r["ready"] for r in shortcut)
    task_upper = median(r["ready"] for r in task)
    shortcut_lower, task_lower = lower(shortcut), lower(task)
    return {
        "observed_median_difference": shortcut_upper - task_upper,
        "lower": None if shortcut_lower is None else shortcut_lower - task_upper,
        "upper": None if task_lower is None else shortcut_upper - task_lower,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--baseline", choices=("sign_in_utc", "explorer_started_utc"), required=True)
    args = parser.parse_args()
    try:
        report = compare(sorted(args.directory.glob("*.json")), args.baseline)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(json.dumps(report, indent=2))
