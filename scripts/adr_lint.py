#!/usr/bin/env python3
"""Checks the ADRs' form, as lint.yml does: the root docs/adr/ and every plugin's.

    scripts/adr_lint.py    # prints each fault as path:line: message; exit 1 if there are any

Each ADR has:
- a file name such as 0002-gpl-licence.md, with a number no other ADR in its folder has;
- front matter with a status that starts with `proposed`, `accepted` or `superseded by ADR NNNN`.
  More can follow, as in `accepted (built)`, and an ADR it names must exist;
- one title, a `# ` heading.

Links to ADRs are checked in every Markdown file. A mention without a link, such as "ADR 0025", isn't:
it can mean another plugin's ADR, which only its sentence says. Runs on Python 3.10.
"""

import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parent.parent

# Numbers used twice before this check. An ADR's number is quoted in code, commits and other ADRs, so
# these stay. Don't add to them: give a new ADR the next free number.
KNOWN_DUPLICATES = {
    ("plugins/open-bass-pedalboard/docs/adr", "0025"),
    ("plugins/open-bass-pedalboard/docs/adr", "0026"),
    ("plugins/open-bitcrusher/docs/adr", "0014"),
    ("plugins/open-flanger/docs/adr", "0012"),
    ("plugins/open-reverb/docs/adr", "0017"),
    ("plugins/open-transient-shaper/docs/adr", "0013"),
}

ADR_FOLDER = re.compile(r"^(plugins/[^/]+/)?docs/adr$")
NAME = re.compile(r"^(\d{4})-[a-z0-9]+(-[a-z0-9]+)*\.md$")
STATUS = re.compile(r"^(proposed|accepted|superseded by ADR \d{4})\b")
LINK = re.compile(r"\]\(<?([^)\s>]+)")
CODE_SPAN = re.compile(r"(`+)(?!`).*?(?<!`)\1(?!`)")
FENCE = re.compile(r"^\s*(```+|~~~+)")


def prose(text):
    """The numbered lines of `text`, without its code blocks and code spans."""
    fence = None
    for number, line in enumerate(text.splitlines(), 1):
        mark = FENCE.match(line)
        if fence:
            if mark and mark[1].startswith(fence):
                fence = None
        elif mark:
            fence = mark[1]
        else:
            yield number, CODE_SPAN.sub("", line)


def front_matter(text):
    """The front matter's keys, each with its line number and value, or None without front matter."""
    lines = text.splitlines()
    if not lines or lines[0] != "---" or "---" not in lines[1:]:
        return None
    keys = {}
    for number, line in enumerate(lines[1:lines.index("---", 1)], 2):
        key, colon, value = line.partition(":")
        if colon:
            keys[key.strip()] = (number, value.strip())
    return keys


def check_adr(text, numbers):
    """The faults in one ADR, as (line, message). `numbers` are the ADRs its status can name."""
    faults = []
    keys = front_matter(text)
    if keys is None:
        faults.append((1, "no front matter with a status (docs/coding-standards.md)"))
    elif "status" not in keys:
        faults.append((1, "no status in the front matter"))
    else:
        line, status = keys["status"]
        if not STATUS.match(status):
            faults.append((line, f"status {status!r} doesn't start with proposed, accepted or superseded by ADR NNNN"))
        for number in re.findall(r"\bADR (\d{4})\b", status):
            if number not in numbers:
                faults.append((line, f"the status names ADR {number}, which doesn't exist"))
    titles = [number for number, line in prose(text) if line.startswith("# ")]
    if not titles:
        faults.append((1, "no title: a line that starts with a single #"))
    faults += [(number, "a second title: use ## for a section") for number in titles[1:]]
    return faults


def check_links(path, text, files):
    """The links in the Markdown file `path` to ADRs that aren't in `files`, as (line, message)."""
    faults = []
    for number, line in prose(text):
        for target in LINK.findall(line):
            if re.match(r"[a-z][a-z0-9+.-]*:|#|/", target, re.IGNORECASE):
                continue
            parts = []
            for part in (PurePosixPath(path).parent / target.split("#")[0]).parts:
                if part == ".." and parts:
                    parts.pop()
                else:
                    parts.append(part)
            linked = PurePosixPath(*parts)
            if linked.suffix == ".md" and ADR_FOLDER.match(str(linked.parent)) and str(linked) not in files:
                faults.append((number, f"links to {linked}, which doesn't exist"))
    return faults


def check(files, known_duplicates=frozenset()):
    """Every fault in `files`, a map of each Markdown file's path to its text, as path:line: message."""
    folders = {}
    faults = []
    for path in sorted(files):
        folder, name = str(PurePosixPath(path).parent), PurePosixPath(path).name
        if ADR_FOLDER.match(folder):
            if match := NAME.match(name):
                folders.setdefault(folder, {}).setdefault(match[1], []).append(path)
            else:
                faults.append((path, 1, "an ADR's file name is NNNN-lower-case-words.md"))

    for folder, numbers in folders.items():
        known = set(numbers) | set(folders.get("docs/adr", {}))
        for number, paths in numbers.items():
            if len(paths) > 1 and (folder, number) not in known_duplicates:
                faults += [(path, 1, f"ADR {number} is also {PurePosixPath(paths[0]).name}") for path in paths[1:]]
            for path in paths:
                faults += [(path, *fault) for fault in check_adr(files[path], known)]

    for path, text in files.items():
        faults += [(path, *fault) for fault in check_links(path, text, files)]
    return [f"{path}:{line}: {message}" for path, line, message in sorted(faults)]


def main():
    # Untracked files too, so a new ADR is checked before it's staged. Deleted ones are still listed.
    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "*.md"],
                            cwd=ROOT, check=True, capture_output=True, text=True).stdout
    files = {path: (ROOT / path).read_text(encoding="utf-8")
             for path in listed.split("\0") if path and (ROOT / path).is_file()}
    faults = check(files, KNOWN_DUPLICATES)
    for fault in faults:
        print(fault)
    adrs = sum(1 for path in files if ADR_FOLDER.match(str(PurePosixPath(path).parent)))
    print(f"ADRs checked: {adrs}. Faults: {len(faults)}.")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
