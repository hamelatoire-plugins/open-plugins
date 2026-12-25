#!/usr/bin/env python3
"""Which plugins and shared crates a change affects (ADR 0009).

A package is affected when a changed file is in its directory, or when it depends, through a
path dependency, on an affected package. A change outside every package (the root Cargo.toml,
Cargo.lock, xtask/, the build workflow, this script) affects everything. A change only to
documentation or a website affects nothing.

    scripts/affected.py --base <rev>        # files changed between <rev> and HEAD
    scripts/affected.py --all               # everything (the weekly run, the build:all label)

Prints a JSON summary, and with --github-output writes the step outputs `any`, `plugins` and
`test_args` (`-p a -p b`, for `cargo test` and `cargo xtask bundle`).
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import PurePosixPath

# Files that change nothing a build or a test can see.
IGNORED = [
    re.compile(r"(^|/)[^/]+\.md$"),
    re.compile(r"^docs/"),
    re.compile(r"^\.claude/"),
    re.compile(r"^plugins/[^/]+/(docs|site)/"),
    re.compile(r"^\.github/workflows/(pages|auto-author-assign|lint)\.yml$"),
    # The linters' settings and lists: lint.yml runs in full on every change.
    re.compile(r"^\.github/actionlint\.yaml$"),
    re.compile(r"^scripts/(test_)?lint\.py$"),
    re.compile(r"^(COPYING|\.gitignore|rustfmt\.toml)$"),
    re.compile(r"(^|/)\.gitkeep$"),
]


def packages_from_metadata(metadata):
    """The workspace's packages as {name: (directory relative to the root, [path dependencies])}."""
    root = PurePosixPath(metadata["workspace_root"].replace("\\", "/"))
    members = set(metadata["workspace_members"])
    packages = {}
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        directory = PurePosixPath(package["manifest_path"].replace("\\", "/")).parent.relative_to(root)
        deps = [d["name"] for d in package["dependencies"] if d.get("path")]
        packages[package["name"]] = (str(directory), deps)
    return packages


def owners(packages, changed):
    """Returns (everything, set of packages whose own directory a changed path is in)."""
    direct = set()
    for path in changed:
        if any(p.search(path) for p in IGNORED):
            continue
        owner = None
        for name, (directory, _) in packages.items():
            # Only plugins and shared crates own their files: xtask/ is the build, like Cargo.lock.
            if not directory.startswith(("plugins/", "crates/")):
                continue
            if path == directory or path.startswith(directory + "/"):
                # The deepest directory wins, should one package ever sit inside another.
                if owner is None or len(directory) > len(packages[owner][0]):
                    owner = name
        if owner is None:
            return True, set(packages)
        direct.add(owner)
    return False, direct


def dependents(packages, names):
    """The packages that depend, through path dependencies, on any of `names`, and `names`."""
    result = set(names)
    grew = True
    while grew:
        grew = False
        for name, (_, deps) in packages.items():
            if name not in result and any(d in result for d in deps):
                result.add(name)
                grew = True
    return result


def affected(packages, changed):
    """Returns (everything, set of affected package names) for a list of changed paths."""
    everything, direct = owners(packages, changed)
    return everything, set(packages) if everything else dependents(packages, direct)


def split(packages, names):
    plugins = sorted(n for n in names if packages[n][0].startswith("plugins/"))
    crates = sorted(n for n in names if packages[n][0].startswith("crates/"))
    return plugins, crates


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--base", help="the revision to compare HEAD with")
    group.add_argument("--all", action="store_true", help="treat every package as affected")
    parser.add_argument("--github-output", action="store_true", help="write the step outputs to $GITHUB_OUTPUT")
    args = parser.parse_args(argv)

    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        check=True, capture_output=True, text=True).stdout)
    packages = packages_from_metadata(metadata)

    if args.all:
        everything, names = True, set(packages)
        changed = []
    else:
        changed = subprocess.run(["git", "diff", "--name-only", args.base, "HEAD"],
                                 check=True, capture_output=True, text=True).stdout.split()
        everything, names = affected(packages, changed)

    plugins, crates = split(packages, names)
    tested = plugins + crates
    summary = {"everything": everything, "changed": changed, "plugins": plugins, "crates": crates}
    print(json.dumps(summary, indent=2))

    if args.github_output:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write(f"any={'true' if tested else 'false'}\n")
            out.write(f"plugins={' '.join('-p ' + p for p in plugins)}\n")
            out.write(f"test_args={' '.join('-p ' + p for p in tested)}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
