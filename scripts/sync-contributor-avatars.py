#!/usr/bin/env python3
"""Synchronize contributor avatars from the credited GitHub profiles."""
import argparse
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
PROFILE = re.compile(r"^\| \[([^\]]+)\]\(https://github\.com/([A-Za-z0-9](?:[A-Za-z0-9-]{0,38}))\) \|")

PAGES = (
    ("README.md", '<p align="center">\n<!-- contributor-avatars -->',
     '<!-- /contributor-avatars -->\n</p>'),
    ("packaging/apt/index.html", '        <ul class="contributor-faces" aria-label="Contributor profiles">',
     '        </ul>'),
)


def profiles(credits):
    section = credits.split("## People behind Klicky\n", 1)[1].split("\n## ", 1)[0]
    names = []
    seen = set()
    for line in section.splitlines():
        match = PROFILE.match(line)
        if not match:
            continue
        name = match[2]
        if name.lower() in seen:
            raise ValueError(f"Duplicate contributor profile: {name}")
        seen.add(name.lower())
        names.append(name)
    if not names:
        raise ValueError("No credited GitHub profiles found")
    return names


def credit_required(credits, login, account_type, exempt=False):
    """Check the PR author, not the actor who pushed the latest commit."""
    if account_type == "Bot" or exempt:
        return False
    return login.lower() not in {name.lower() for name in profiles(credits)}


def avatar(name, website=False):
    size = 56 if website else 48
    extra = ' loading="lazy" referrerpolicy="no-referrer"' if website else ""
    title = f' title="{name}"'
    img = f'<img src="https://github.com/{name}.png?size=96" width="{size}" height="{size}"{extra} alt="{name}"'
    if website:
        return f'          <li><a href="https://github.com/{name}" target="_blank" rel="noopener noreferrer"{title}>{img} /></a></li>'
    return f'<a href="https://github.com/{name}">{img}{title}></a>'


def split_block(text, start, end):
    if text.count(start) != 1:
        raise ValueError(f"Expected exactly one block: {start}")
    before, rest = text.split(start, 1)
    block, after = rest.split(end, 1)
    return before, block, after


def replace_block(text, start, end, lines):
    before, _, after = split_block(text, start, end)
    return before + start + "\n" + "\n".join(lines) + "\n" + end + after


def render(readme, website, names):
    rows = [avatar(name) + ("<br>" if (i + 1) % 5 == 0 and i + 1 < len(names) else "")
            for i, name in enumerate(names)]
    return (
        replace_block(readme, *PAGES[0][1:], rows),
        replace_block(website, *PAGES[1][1:], [avatar(name, True) for name in names]),
    )


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT).decode("utf-8")


def verify_against_base(base, current, names, generated_only=False):
    if not re.fullmatch(r"[0-9a-f]{40}", base):
        raise ValueError("Base must be a full Git commit SHA")
    original = tuple(git("show", f"{base}:{path}") for path, _, _ in PAGES)
    if generated_only:
        changed = set(git("diff", "--name-only", "-z", base, "HEAD", "--").split("\0")) - {""}
        if (changed - {path for path, _, _ in PAGES}
                or git("status", "--porcelain", "--untracked-files=all")
                or git("diff", "--summary", base, "HEAD", "--")):
            raise ValueError("Avatar commit contains changes outside the two generated outputs")
        if tuple(current) != render(*original, names):
            raise ValueError("Avatar commit must change only canonical generated sections")
        return
    expected = render(*current, names)
    for (path, start, end), old, new, canonical in zip(PAGES, original, current, expected):
        block = split_block(new, start, end)[1]
        if block not in (split_block(old, start, end)[1], split_block(canonical, start, end)[1]):
            raise ValueError(f"Manual avatar edits in {path}; update CONTRIBUTORS.md instead")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="Require exact canonical output")
    mode.add_argument("--check-pr", metavar="BASE_SHA", help="Allow unchanged or canonical PR avatar sections")
    mode.add_argument("--verify-generated", metavar="BASE_SHA", help="Restrict a repair commit to generated sections")
    mode.add_argument("--check-author", metavar="LOGIN")
    parser.add_argument("--account-type", default="User")
    parser.add_argument("--credit-exempt", action="store_true")
    parser.add_argument("--credits-file", type=Path, default=ROOT / "CONTRIBUTORS.md")
    args = parser.parse_args()
    if args.check_author:
        if credit_required(args.credits_file.read_text(encoding="utf-8"),
                           args.check_author, args.account_type, args.credit_exempt):
            parser.exit(2, "Add your own entry to CONTRIBUTORS.md; see CONTRIBUTING.md#contributor-credit.\n")
        return
    paths = [ROOT / path for path, _, _ in PAGES]
    original = [p.read_text(encoding="utf-8") for p in paths]
    if args.verify_generated:
        original = [p.read_bytes().decode("utf-8") for p in paths]
    names = profiles((ROOT / "CONTRIBUTORS.md").read_text(encoding="utf-8"))
    if args.check_pr or args.verify_generated:
        try:
            verify_against_base(args.check_pr or args.verify_generated, original, names,
                                generated_only=bool(args.verify_generated))
        except ValueError as error:
            parser.exit(1, f"{error}\n")
        return
    updated = render(*original, names)
    changed = [p for p, old, new in zip(paths, original, updated) if old != new]
    if args.check and changed:
        parser.exit(1, "Contributor avatars need synchronization\n")
    if not args.check:
        for p, old, new in zip(paths, original, updated):
            if old != new:
                p.write_text(new, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
