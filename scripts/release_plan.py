#!/usr/bin/env python3
"""Which plugins a push to main or a tag releases, and as which version (ADR 0008).

    scripts/release_plan.py --labels "release:minor" --base <rev>   # a merged pull request
    scripts/release_plan.py --tag open-tilt-eq/v0.2.0               # a pushed tag

A merged pull request with release:patch, release:minor or release:major releases every plugin
whose own directory it changed, each bumped from its newest <repo>/vX.Y.Z tag (0.1.0 if it has
none). With release:all-affected as well, it also releases every plugin that uses a changed
shared crate, or every plugin for a change to the workspace itself. A pushed tag releases that
plugin at that version. Prints the plan as JSON; with --github-output writes `releases` (the
JSON) and `any` to $GITHUB_OUTPUT.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

from affected import IGNORED, affected, packages_from_metadata

LEVELS = ["major", "minor", "patch"]
VERSION = re.compile(r"(\d+)\.(\d+)\.(\d+)")


def plugins_by_repo(packages):
    """{repository name: crate name} for every package under plugins/."""
    return {d.split("/", 1)[1]: name for name, (d, _) in packages.items() if d.startswith("plugins/")}


def bump(tags, repo, level):
    """The next version of `repo` from its tags, bumped by `level`."""
    versions = sorted(tuple(map(int, m.groups())) for t in tags
                      if t.startswith(repo + "/v") and (m := VERSION.fullmatch(t[len(repo) + 2:])))
    if not versions:
        return "0.1.0"
    major, minor, patch = versions[-1]
    return {"major": f"{major + 1}.0.0", "minor": f"{major}.{minor + 1}.0", "patch": f"{major}.{minor}.{patch + 1}"}[level]


def plan_for_merge(packages, changed, labels, tags):
    level = next((lv for lv in LEVELS if f"release:{lv}" in labels), None)
    if level is None:
        return []
    repos = plugins_by_repo(packages)
    released = set()
    for path in changed:
        if any(p.search(path) for p in IGNORED):
            continue
        m = re.match(r"plugins/([^/]+)/", path)
        if m and m.group(1) in repos:
            released.add(m.group(1))
    if "release:all-affected" in labels:
        _, names = affected(packages, changed)
        released |= {repo for repo, crate in repos.items() if crate in names}
    return [entry(repo, repos[repo], bump(tags, repo, level)) for repo in sorted(released)]


def plan_for_tag(packages, tag):
    m = re.fullmatch(r"([^/]+)/v(\d+\.\d+\.\d+)", tag)
    if not m:
        sys.exit(f"Not a plugin release tag: {tag}")
    repos = plugins_by_repo(packages)
    if m.group(1) not in repos:
        sys.exit(f"No plugin in plugins/{m.group(1)}")
    return [entry(m.group(1), repos[m.group(1)], m.group(2))]


def entry(repo, crate, version):
    return {"repo": repo, "crate": crate, "version": version, "tag": f"{repo}/v{version}"}


def title(root, repo):
    """The plugin's name, from the first heading of its README."""
    readme = root / "plugins" / repo / "README.md"
    for line in readme.read_text(encoding="utf-8").splitlines() if readme.exists() else []:
        if line.startswith("# "):
            return line[2:].strip()
    return repo


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--base", help="the commit before the merge")
    group.add_argument("--tag", help="a pushed tag, <repo>/vX.Y.Z")
    parser.add_argument("--labels", default="", help="the merged pull request's labels, comma-separated")
    parser.add_argument("--github-output", action="store_true")
    args = parser.parse_args(argv)

    run = lambda *cmd: subprocess.run(cmd, check=True, capture_output=True, text=True).stdout
    root = Path(run("git", "rev-parse", "--show-toplevel").strip())
    packages = packages_from_metadata(json.loads(run("cargo", "metadata", "--format-version", "1", "--no-deps")))
    if args.tag:
        plan = plan_for_tag(packages, args.tag)
    else:
        labels = {label.strip() for label in args.labels.split(",") if label.strip()}
        changed = run("git", "diff", "--name-only", args.base, "HEAD").split()
        plan = plan_for_merge(packages, changed, labels, run("git", "tag", "--list").split())
    for item in plan:
        item["title"] = title(root, item["repo"])

    print(json.dumps(plan, indent=2))
    if args.github_output:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write(f"releases={json.dumps(plan, separators=(',', ':'))}\n")
            out.write(f"any={'true' if plan else 'false'}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
