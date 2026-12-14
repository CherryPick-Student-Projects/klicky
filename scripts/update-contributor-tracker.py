"""Render the upstream contributor tracker without executing issue or PR content."""
import argparse
import json
import re
import subprocess

REPOSITORY = "Muneer320/klicky"
TRACKER = 396
START = "<!-- contributor-tracker:start -->"
END = "<!-- contributor-tracker:end -->"


def text(value):
    value = re.sub(r"<[^>]*>", "", str(value or ""))
    value = " ".join(value.split())
    return value.replace("&", "&amp;").replace("\\", "&#92;").replace("<", "&lt;").replace(">", "&gt;").replace("|", "&#124;").replace("[", "&#91;").replace("]", "&#93;").replace("`", "&#96;").replace("@", "@\u200b")


def description(body):
    lines = []
    fence = None
    comment = False
    for line in (body or "").splitlines():
        if fence:
            marker = re.match(r"^(`{3,}|~{3,})(.*)$", line.strip())
            if marker and marker[1][0] == fence[0] and len(marker[1]) >= fence[1] and not marker[2].strip():
                fence = None
            continue
        if comment:
            _, close, line = line.partition("-->")
            if not close:
                continue
            comment = False
        while "<!--" in line:
            before, _, remaining = line.partition("<!--")
            _, close, after = remaining.partition("-->")
            line = before + after
            if not close:
                comment = True
                break
        line = line.strip()
        marker = re.match(r"^(`{3,}|~{3,})", line)
        if marker:
            fence = (marker[1][0], len(marker[1]))
            continue
        if not line and lines:
            break
        if not line or line.startswith(("#", ">")):
            continue
        lines.append(line)
    result = text(" ".join(lines))
    return result if len(result) <= 180 else result[:177] + "..."


def people(assignees):
    # Links identify assignees without sending repeated @mention notifications.
    return ", ".join(f"[{text(person['login'])}](https://github.com/{person['login']})" for person in assignees) or "Unassigned"


def render(issues, pulls):
    groups = {name: [] for name in (
        "Available first contributions", "More available work", "Assigned issues",
        "Planning, blocked and external dependencies", "Other open issues",
    )}
    for issue in sorted(issues, key=lambda item: item["number"]):
        if issue.get("pull_request") or issue["number"] == TRACKER or issue["state"] != "open":
            continue
        labels = {label["name"] for label in issue["labels"]}
        if issue["assignees"]:
            group = "Assigned issues"
        elif labels & {"planning", "blocked", "reserved-for-me"}:
            group = "Planning, blocked and external dependencies"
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
            lines += ["| Issue | Description | Level | Labels | Assigned to |", "|---|---|---|---|---|"]
            for issue in items:
                labels = sorted(label["name"] for label in issue["labels"])
                levels = [label for label in labels if re.fullmatch(r"level [123]", label)]
                level = text(", ".join(levels)) if levels else "Not graded"
                shown_labels = ", ".join(text(label) for label in labels if label not in levels)
                link = f"[#{issue['number']} {text(issue['title'])}](https://github.com/{REPOSITORY}/issues/{issue['number']})"
                lines.append(f"| {link} | {description(issue.get('body'))} | {level} | {shown_labels} | {people(issue['assignees'])} |")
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


def api(endpoint, payload=None, paginate=False):
    command = ["gh", "api", endpoint]
    if paginate:
        command += ["--paginate", "--slurp"]
    if payload is not None:
        command += ["--method", "PATCH", "--input", "-"]
    result = subprocess.run(command, input=json.dumps(payload) if payload is not None else None,
                            capture_output=True, text=True, encoding="utf-8", timeout=45, check=True)
    return json.loads(result.stdout)


def snapshot():
    issues = api(f"repos/{REPOSITORY}/issues?state=open&per_page=100", paginate=True)
    pulls = api(f"repos/{REPOSITORY}/pulls?state=open&per_page=100", paginate=True)
    return render([item for page in issues for item in page], [item for page in pulls for item in page])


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
        api(endpoint, {"body": updated})
        print(f"Updated contributor tracker #{TRACKER}")
    else:
        print("Contributor tracker is already current")


if __name__ == "__main__":
    main()
