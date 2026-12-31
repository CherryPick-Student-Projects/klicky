"""Render the upstream contributor tracker without executing issue or PR content."""
import argparse
import json
import re
import subprocess
import time
from datetime import datetime, timedelta, timezone

REPOSITORY = "Muneer320/klicky"
TRACKER = 396
PAGE_SIZE = 100
MAX_SNAPSHOT_REQUESTS = 150
# Reserve 60s for three publication calls and 90s for checkout and overhead.
SNAPSHOT_SECONDS = 150
START = "<!-- contributor-tracker:start -->"
END = "<!-- contributor-tracker:end -->"


# Prefer complete quoted attributes, then fall back to the next > for malformed tags.
TOKEN = re.compile(r"""<!--.*?(?:-->|$)|<(?:[^<>"']|"[^"]*"|'[^']*')*>|<[^<>]*>|`+""", re.DOTALL)


# In descriptions, consume a fence or a comment first, whichever opens first.
BLOCK_TOKEN = re.compile(
    r"(?m:^[ \t]*(?P<fence>`{3,}|~{3,})[^\n]*)|" + TOKEN.pattern, re.DOTALL
)


def strip_markup(value, *, blocks=False):
    # A closing delimiter can occur inside what only looks like an HTML tag.
    # Index raw runs once, then skip whole code spans when looking for markup.
    next_run = {}
    ends = {}
    boundaries = r"\n[ \t\r]*\n|(?m:^[ \t]*(?:`{3,}|~{3,})[^\n]*)|`+"
    for run in reversed(list(re.finditer(boundaries, value))):
        if run[0].startswith("\n") or re.match(r"^[ \t]*(?:`{3,}|~{3,})", run[0]):
            next_run.clear()
            continue
        width = run.end() - run.start()
        if width in next_run:
            ends[run.start()] = next_run[width]
        next_run[width] = run.end()

    pattern = BLOCK_TOKEN if blocks else TOKEN
    parts = []
    start = pos = 0
    while token := pattern.search(value, pos):
        if token.lastgroup == "fence":
            fence = token["fence"]
            closing = re.compile(rf"(?m)^[ \t]*{fence[0]}{{{len(fence)},}}[ \t\r]*$")
            close = closing.search(value, token.end())
            pos = close.end() if close else len(value)
        else:
            pos = ends.get(token.start(), token.end())
            if token[0].startswith("`") or (blocks and not token[0].startswith("<!--")):
                continue
        parts.append(value[start:token.start()])
        # A removed block on its own line must not create a paragraph break.
        if blocks and (not token.start() or value[token.start() - 1] == "\n"):
            if value.startswith("\n", pos):
                pos += 1
        start = pos
    parts.append(value[start:])
    return "".join(parts)


def text(value, *, limit=None):
    value = strip_markup(str(value or ""))
    value = " ".join(value.split())
    # Count visible characters before escaping expands them into HTML entities.
    if limit is not None and len(value) > limit:
        value = value[:limit - 3] + "..."
    return value.replace("&", "&amp;").replace("\\", "&#92;").replace("<", "&lt;").replace(">", "&gt;").replace("|", "&#124;").replace("[", "&#91;").replace("]", "&#93;").replace("`", "&#96;").replace("@", "@\u200b")


def description(body):
    lines = []
    body = (body or "").replace("\r\n", "\n").replace("\r", "\n")
    for line in strip_markup(body, blocks=True).splitlines():
        line = line.strip()
        if not line and lines:
            break
        if not line or line.startswith(("#", ">")):
            continue
        lines.append(line)
    return text(" ".join(lines), limit=180)


def people(assignees):
    # Links identify assignees without sending repeated @mention notifications.
    links = []
    for person in assignees:
        login = (person or {}).get("login")
        links.append(f"[{text(login)}](https://github.com/{login})" if login else "Deleted account")
    return ", ".join(links) or "Unassigned"


def tracked(issue):
    return not issue.get("pull_request") and issue["number"] != TRACKER and issue["state"] == "open"


def same_user(person, assignee):
    if not person or not assignee:
        return False
    if person.get("id") is not None and assignee.get("id") is not None:
        return person["id"] == assignee["id"]
    login = person.get("login")
    return bool(login) and login.casefold() == (assignee.get("login") or "").casefold()


def assignment_age(person, events, now):
    """Match the subject of each event, including self-assignments, never the actor."""
    history = []
    for event in events:
        if event.get("event") not in ("assigned", "unassigned"):
            continue
        if not same_user(person, event.get("assignee")):
            continue
        try:
            when = datetime.fromisoformat(event["created_at"].replace("Z", "+00:00"))
        except (KeyError, AttributeError, ValueError, TypeError):
            return "Unknown"
        if when.tzinfo is None or when > now:
            return "Unknown"
        # GitHub timestamps have second precision. Break ties by event ID.
        history.append((when, event.get("id") or 0, event["event"]))

    # Repeated assignment notifications do not restart an uninterrupted period.
    start = None
    for when, _, action in sorted(history):
        if action == "unassigned":
            start = None
        elif start is None:
            start = when
    if start is None:
        return "Unknown"
    periods = (now - start) // timedelta(hours=12)
    if not periods:
        return "Less than 0.5 days"
    days = str(periods // 2) + (".5" if periods % 2 else "")
    return "1 day" if periods == 2 else f"{days} days"


def assigned_for(assignees, events, now):
    parts = []
    for person in assignees:
        age = assignment_age(person, events, now)
        if len(assignees) > 1:
            login = text((person or {}).get("login")) or "Deleted account"
            age = f"{login}: {age}"
        parts.append(age)
    return "; ".join(parts)


def render(issues, pulls, *, histories=None, now=None):
    histories = histories or {}
    now = now or datetime.now(timezone.utc)
    groups = {name: [] for name in (
        "Available first contributions", "More available work", "Assigned issues",
        "Planning and reserved work", "Blocked and external dependencies", "Other open issues",
    )}
    for issue in sorted(issues, key=lambda item: item["number"]):
        if not tracked(issue):
            continue
        labels = {label["name"] for label in issue["labels"]}
        if issue["assignees"]:
            group = "Assigned issues"
        elif "blocked" in labels:
            group = "Blocked and external dependencies"
        elif labels & {"planning", "reserved-for-me"}:
            group = "Planning and reserved work"
        elif "good first issue" in labels:
            group = "Available first contributions"
        elif "help wanted" in labels:
            group = "More available work"
        else:
            group = "Other open issues"
        groups[group].append(issue)

    count = sum(len(items) for items in groups.values())
    lines = [START, f"**{count} open issues** · **{len(groups['Assigned issues'])} assigned** · **{len(groups['Available first contributions'])} unassigned first-contribution tasks**", "",
             "Unassigned is not a reservation: read the issue's latest comments and linked work, then wait for assignment before starting. Planning and blocked items need agreement or a dependency first.", ""]
    for name, items in groups.items():
        details = "<details open>" if name == "Available first contributions" else "<details>"
        lines += [details, f"<summary><strong>{name} ({len(items)})</strong></summary>", ""]
        if not items:
            lines += ["None currently.", ""]
        else:
            assigned = name == "Assigned issues"
            header = "| Issue | Description | Level | Labels | Assigned to |"
            if assigned:
                header += " Assigned for |"
            lines += [header, "|" + "---|" * (6 if assigned else 5)]
            for issue in items:
                labels = sorted(label["name"] for label in issue["labels"])
                levels = [label for label in labels if re.fullmatch(r"level [123]", label)]
                level = text(", ".join(levels)) if levels else "Not graded"
                shown_labels = ", ".join(text(label) for label in labels if label not in levels)
                link = f"[#{issue['number']} {text(issue['title'])}](https://github.com/{REPOSITORY}/issues/{issue['number']})"
                row = (f"| {link} | {description(issue.get('body'))} | {level} | "
                       f"{shown_labels} | {people(issue['assignees'])} |")
                if assigned:
                    events = histories.get(issue["number"], [])
                    row += f" {assigned_for(issue['assignees'], events, now)} |"
                lines.append(row)
            lines.append("")
        lines += ["</details>", ""]

    open_pulls = [pull for pull in pulls if pull["state"] == "open"]
    lines += ["<details>", f"<summary><strong>Open pull requests ({len(open_pulls)})</strong></summary>", ""]
    if open_pulls:
        lines += ["| Pull request | Author | State |", "|---|---|---|"]
        for pull in sorted(open_pulls, key=lambda item: item["number"]):
            link = f"[#{pull['number']} {text(pull['title'])}](https://github.com/{REPOSITORY}/pull/{pull['number']})"
            author = people([pull['user']]) if pull.get('user') else "Deleted account"
            state = "Draft" if pull.get("draft") else "Open for review"
            lines.append(f"| {link} | {author} | {state} |")
        lines += ["", "Open for review does not mean approved or ready to merge.", ""]
    else:
        lines += ["None currently.", ""]
    lines += ["</details>", END]
    result = "\n".join(lines)
    if len(result) > 60000:
        raise ValueError("Tracker exceeds the issue-body budget; keep the existing body and split the display first")
    return result


def replace_section(body, generated):
    if body.count(START) != 1 or body.count(END) != 1 or body.index(START) >= body.index(END):
        raise ValueError("Tracker must have exactly one ordered pair of generated-section markers")
    before, remainder = body.split(START)
    _, after = remainder.split(END)
    result = before + generated + after
    if len(result) > 65536:
        raise ValueError("Tracker exceeds GitHub's body limit; no update made")
    return result


def api(endpoint, payload=None, *, timeout=20):
    command = ["gh", "api", endpoint]
    if payload is not None:
        command += ["--method", "PATCH", "--input", "-"]
    try:
        result = subprocess.run(command, input=json.dumps(payload) if payload is not None else None,
                                capture_output=True, text=True, encoding="utf-8", timeout=timeout, check=True)
        return json.loads(result.stdout)
    except subprocess.TimeoutExpired:
        reason = f"timed out after {timeout:g}s"
    except subprocess.CalledProcessError as error:
        # Only report known categories and status codes. stderr may contain secrets.
        stderr = error.stderr or ""
        status = re.search(r"HTTP ([1-5][0-9]{2})\b", stderr)
        reason = f"gh exit {error.returncode}"
        if status:
            reason += f", HTTP {status[1]}"
        if "rate limit" in stderr.lower():
            reason += ", rate limited"
        elif "bad credentials" in stderr.lower():
            reason += ", authentication failed"
    except OSError as error:
        reason = f"cannot run gh ({type(error).__name__})"
    except ValueError:
        reason = "invalid JSON response"
    raise RuntimeError(f"GitHub API failed at {endpoint} ({reason}). Check access and rate limits, then retry.")


def snapshot(now=None):
    now = now or datetime.now(timezone.utc)
    # Initial lists and histories share 150 requests. Each list can be
    # rechecked once up to its original page count, under the same deadline.
    remaining = MAX_SNAPSHOT_REQUESTS
    deadline = time.monotonic() + SNAPSHOT_SECONDS

    def pages(endpoint, *, recheck_pages=None):
        nonlocal remaining
        rows = []
        separator = "&" if "?" in endpoint else "?"
        limit = remaining if recheck_pages is None else recheck_pages
        for page in range(1, limit + 1):
            if recheck_pages is None:
                remaining -= 1
            seconds_left = deadline - time.monotonic()
            if seconds_left <= 0:
                raise RuntimeError(f"Snapshot deadline reached at {endpoint}. Check API latency and retry.")
            url = f"repos/{REPOSITORY}/{endpoint}{separator}per_page={PAGE_SIZE}&page={page}"
            batch = api(url, timeout=min(20, seconds_left))
            if not isinstance(batch, list) or not all(isinstance(item, dict) for item in batch):
                raise RuntimeError(f"Unexpected response for {endpoint}. Check GitHub API access.")
            rows.extend(batch)
            if len(batch) < PAGE_SIZE:
                return rows
        if recheck_pages is not None:
            raise RuntimeError(f"List grew during reconciliation at {endpoint}. Retry the refresh.")
        raise RuntimeError(f"Snapshot request budget exhausted at {endpoint}. Review pagination before retrying.")

    def open_items(resource):
        endpoint = f"{resource}?state=open"

        def numbers(items):
            ids = {item["number"] for item in items}
            if len(ids) != len(items):
                raise RuntimeError(f"Duplicate entry in open {resource} during pagination. Retry the refresh.")
            return ids

        before = remaining
        items = pages(endpoint)
        initial = numbers(items)
        # A closure can shift a row onto an already-read page without a
        # duplicate. Check membership even when the last page was empty.
        if len(items) >= PAGE_SIZE:
            current = pages(endpoint, recheck_pages=before - remaining)
            if numbers(current) != initial:
                raise RuntimeError(f"Open {resource} changed during pagination. Retry the refresh.")
            return current
        return items

    issues = open_items("issues")
    pulls = open_items("pulls")
    histories = {}
    for issue in issues:
        number = issue["number"]
        if tracked(issue) and issue["assignees"]:
            histories[number] = pages(f"issues/{number}/events")
    generated = render(issues, pulls, histories=histories, now=now)
    if time.monotonic() >= deadline:
        raise RuntimeError("Snapshot deadline reached. Check API latency and retry.")
    return generated


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--publish", action="store_true", help="Update only the generated section of the fixed upstream tracker")
    args = parser.parse_args()
    generated = snapshot()
    if not args.publish:
        print(generated)
        return
    endpoint = f"repos/{REPOSITORY}/issues/{TRACKER}"
    issue = api(endpoint)
    updated = replace_section(issue["body"], generated)
    if updated != issue["body"]:
        # GitHub does not guarantee conditional issue writes. Recheck immediately
        # before PATCH to catch edits since the initial read, including marker changes.
        if api(endpoint)["body"] != issue["body"]:
            raise RuntimeError("Tracker body changed during refresh. Review the edit and rerun.")
        api(endpoint, {"body": updated})
        print(f"Updated contributor tracker #{TRACKER}")
    else:
        print("Contributor tracker is already current")


if __name__ == "__main__":
    try:
        main()
    except RuntimeError as error:
        raise SystemExit(str(error)) from error
