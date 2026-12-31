#!/usr/bin/env python3
from __future__ import annotations

import fnmatch
import os
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parent.parent
SKIP_PARTS = {".git", "target", "node_modules"}


# A "[", or a "]" with the "(" that makes it end a label. Targets are read where a
# label ends, so brackets inside it cannot hide the link. An odd number of
# backslashes escapes a bracket, which then opens or closes nothing.
_BRACKET = re.compile(r"(?<!\\)(?:\\\\)*(\[|\]\(?)")
_MAX_NESTING = 32
# HTML block tags can interrupt a paragraph; inline tags such as <em> cannot.
_BLOCK_HTML_TAGS = (
    "address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|"
    "dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|"
    "frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|"
    "nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|"
    "td|tfoot|th|thead|title|tr|track|ul"
)
_BLOCK_BREAK = re.compile(
    r"\n(?:[ \t]*\n| {0,3}(?:#{1,6}(?:[ \t]|$)|>|"
    r"(?:[-+*]|1[.)])[ \t]+(?=\S)|`{3,}|~{3,}|(?:-+|=+)[ \t]*$|"
    r"(?:\*[ \t]*){3,}$|(?:_[ \t]*){3,}$|(?:-[ \t]*){3,}$|"
    r"<!--|<\?|(?-i:<![A-Z])|(?-i:<!\[CDATA\[)|</?(?:script|pre|style|textarea)(?:[ \t>]|$)|"
    rf"</?(?:{_BLOCK_HTML_TAGS})(?:[ \t]|/?>|$)))",
    re.MULTILINE | re.IGNORECASE,
)


def _skip_space(text: str, i: int) -> int:
    while i < len(text) and text[i].isspace():
        i += 1
    return i


_ANGLE_STOP = re.compile(r"[>\n]")


def _scan_destination(
    text: str, i: int, angle_stop: list[int] | None = None
) -> tuple[int, int, int] | None:
    """Scan an inline link destination starting at ``i``.

    Returns destination bounds and the next index, or None when it is not one.
    A bare destination may hold balanced parentheses, and a backslash escapes the
    next character. The scan is linear, so unfinished links cannot stall it.
    ``angle_stop`` remembers where the last angle destination ended, so many
    unfinished ``<`` openers share one search instead of each rescanning the text.
    """
    if text.startswith("<", i):
        if angle_stop is None:
            angle_stop = [-1]
        if angle_stop[0] < i:
            found = _ANGLE_STOP.search(text, i + 1)
            angle_stop[0] = found.start() if found else len(text)
        j = angle_stop[0]
        if j < len(text) and text[j] == ">":
            return i + 1, j, j + 1
        return None
    depth = 0
    j = i
    while j < len(text):
        char = text[j]
        if char == "\\" and j + 1 < len(text):
            j += 2
            continue
        if char.isspace():
            break
        if char == "(":
            depth += 1
            if depth > _MAX_NESTING:
                return None
        elif char == ")":
            if depth == 0:
                break
            depth -= 1
        j += 1
    if depth != 0 or j == i:
        return None
    return i, j, j


def _skip_title(text: str, i: int) -> int | None:
    """Return the index after an optional quoted or parenthesised title at ``i``."""
    if i >= len(text) or text[i] not in "\"'(":
        return i
    closer = ")" if text[i] == "(" else text[i]
    j = i + 1
    while j < len(text):
        if text[j] == "\\":
            j += 2
            continue
        if text[j] == closer:
            return j + 1
        if text[j] == "(" and closer == ")":
            return None
        j += 1
    return None


def markdown_link_destinations(text: str):
    """Yield the destination of every inline link in ``text``."""
    angle_stop = [-1]
    position = 0
    checked = 0
    open_labels = 0
    while True:
        bracket = _BRACKET.search(text, position)
        if bracket is None:
            return
        position = bracket.end()
        # A label cannot continue into another Markdown block.
        if _BLOCK_BREAK.search(text, checked, bracket.start()):
            open_labels = 0
        checked = position
        if bracket[1] == "[":
            open_labels += 1
            continue
        labelled = open_labels > 0
        open_labels -= labelled
        if bracket[1] == "]":
            continue
        i = _skip_space(text, position)
        scanned = _scan_destination(text, i, angle_stop)
        if scanned is None:
            continue
        start, end, i = scanned
        after = _skip_space(text, i)
        if after > i:
            titled = _skip_title(text, after)
            if titled is None:
                continue
            after = _skip_space(text, titled)
        if after < len(text) and text[after] == ")":
            # A title cannot consume links in a following Markdown block.
            if _BLOCK_BREAK.search(text, bracket.end(), after):
                continue
            yield text[start:end]
            # Whatever sits inside this link, such as a quoted title, is not another
            # link. A "](" with no "[" is not a link, so keep looking inside it.
            if labelled:
                position = after + 1


def repository_files(pattern: str):
    for folder, directories, filenames in os.walk(ROOT):
        current = Path(folder)
        directories[:] = sorted(
            name
            for name in directories
            if name not in SKIP_PARTS and not (current == ROOT and name == ".venv")
        )
        for name in sorted(filenames):
            if name != "AGENTS.md" and fnmatch.fnmatch(name, pattern):
                yield Path(folder) / name


def check_em_dashes(errors: list[str]) -> None:
    for path in repository_files("*"):
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        if chr(0x2014) in text:
            errors.append(f"em dash: {path.relative_to(ROOT)}")


def check_markdown_links(errors: list[str]) -> None:
    for path in repository_files("*.md"):
        text = path.read_text(encoding="utf-8")
        for target in markdown_link_destinations(text):
            if target.lower().startswith(("http://", "https://", "mailto:", "//", "#")):
                continue
            target = target.split("#", 1)[0].split("?", 1)[0]
            target = target.replace(r"\(", "(").replace(r"\)", ")")
            if target and not (path.parent / unquote(target)).resolve().exists():
                errors.append(f"broken link: {path.relative_to(ROOT)} -> {target}")


def check_svg(errors: list[str]) -> None:
    for path in repository_files("*.svg"):
        try:
            ET.parse(path)
        except ET.ParseError as error:
            errors.append(f"invalid SVG: {path.relative_to(ROOT)}: {error}")


def main() -> int:
    errors: list[str] = []
    check_em_dashes(errors)
    check_markdown_links(errors)
    check_svg(errors)

    if errors:
        for error in errors:
            print(error, file=sys.stderr)
        return 1

    print("Documentation checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
