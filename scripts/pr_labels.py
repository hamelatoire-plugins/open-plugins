#!/usr/bin/env python3
"""Labels a pull request with what it changes (ADR 0009). labels.yml runs it on every push to one.

    scripts/pr_labels.py --base main                     # print the labels this branch would get
    scripts/pr_labels.py --base <rev> --repository <owner>/<name> --pr <number>   # set them

- plugin:<repo>: a plugin whose directory it changed, documentation and website included, or whose
  shipped code it affects (scripts/affected.py), such as the users of a changed shared crate. Users
  that only test with the crate don't count, as for a release.
- plugin:many: more than MOST_NAMED plugins. Those whose directory it changed are still named, if
  they aren't too many themselves. The full list is in the output and the run's summary.
- crate:<name>: a shared crate whose directory it changed.
- area:docs, area:website, area:ci, area:packaging: what else it changed. .github/ and scripts/ get
  area:ci and name no plugin, though CI builds every plugin for some of them.

It adds and removes only labels that start with plugin:, crate: or area:, so the release labels and
build:all stay as people set them. Creates a label the first time it's needed. Runs on Python 3.10.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from urllib.parse import quote

from affected import affected, dev_only, packages_from_metadata, versions_since
from release_plan import gh_json, plugins_by_repo, run

# The most plugins named one by one. A widely shared crate has 27 users or more, the others 6 or fewer.
MOST_NAMED = 10

AREAS = {
    "area:docs": re.compile(r"\.md$|^docs/|^plugins/[^/]+/docs/"),
    "area:website": re.compile(r"^(hub|website)/|^plugins/[^/]+/site/"),
    "area:ci": re.compile(r"^(\.github|scripts)/"),
    "area:packaging": re.compile(r"^(bundle|packaging)/|^plugins/[^/]+/(packaging\.toml$|installer/)"),
}

# Each kind of label's prefix: its colour, and its description. This script owns every label with one.
KINDS = {
    "plugin:": ("0e7490", "Affects {} (set by labels.yml)"),
    "crate:": ("7c3aed", "Changes the shared crate {} (set by labels.yml)"),
    "area:": ("6b7280", "Changes the {} (set by labels.yml)"),
}


def ours(label):
    return label.startswith(tuple(KINDS))


def directories(changed, parent):
    """The names of the directories in `parent` that hold a changed file."""
    return {m.group(1) for path in changed if (m := re.match(rf"{parent}/([^/]+)/", path))}


def labels_for(packages, changed, versions=None, ignored=None):
    """Returns (the labels for these changed paths, every plugin they affect, by repository)."""
    own = directories(changed, "plugins")
    # The build and its scripts change no plugin's code.
    code = [path for path in changed if not AREAS["area:ci"].search(path)]
    _, names = affected(packages, code, versions, ignored)
    plugins = own | {repo for repo, crate in plugins_by_repo(packages).items() if crate in names}

    labels = {f"crate:{name}" for name in directories(changed, "crates")}
    labels |= {area for area, pattern in AREAS.items() if any(pattern.search(path) for path in changed)}
    if len(plugins) > MOST_NAMED:
        labels.add("plugin:many")
    named = next((some for some in (plugins, own) if len(some) <= MOST_NAMED), ())
    return labels | {f"plugin:{repo}" for repo in named}, plugins


def changes(wanted, current):
    """Returns (labels to add, labels to remove), sorted. Never removes a label this script doesn't own."""
    return sorted(wanted - current), sorted(label for label in current - wanted if ours(label))


def label_names(path):
    return {label["name"] for page in gh_json("--paginate", "--slurp", f"{path}?per_page=100") for label in page}


def apply(repository, number, wanted):
    """Makes the pull request's labels of our kinds the ones in `wanted`."""
    issue = f"repos/{repository}/issues/{number}/labels"
    add, remove = changes(wanted, label_names(issue))
    existing = label_names(f"repos/{repository}/labels") if add else set()
    for label in add:
        if label not in existing:
            prefix, name = re.match(r"([^:]+:)(.+)", label).groups()
            colour, description = KINDS[prefix]
            text = description.format(f"more than {MOST_NAMED} plugins" if label == "plugin:many" else name)
            # --force, since another pull request's run may have just created it.
            run("gh", "label", "create", label, "--repo", repository, "--color", colour, "--description", text, "--force")
    if add:
        run("gh", "api", issue, *(arg for label in add for arg in ("-f", f"labels[]={label}")))
    for label in remove:
        run("gh", "api", "-X", "DELETE", f"{issue}/{quote(label, safe='')}")
    print(f"Added: {', '.join(add) or 'none'}. Removed: {', '.join(remove) or 'none'}.")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--base", required=True, help="the revision to compare HEAD with")
    parser.add_argument("--repository", help="<owner>/<name>")
    parser.add_argument("--pr", type=int, help="the pull request to label; without it, only prints")
    args = parser.parse_args(argv)
    if (args.pr is None) != (args.repository is None):
        parser.error("--pr and --repository go together")

    # Since the branch left the base, as a pull request shows it. In CI, HEAD is the pull request
    # merged into its base, so this is the base itself.
    base = run("git", "merge-base", args.base, "HEAD").strip()
    # A renamed file counts in both places.
    changed = [p for p in run("git", "diff", "--name-only", "--no-renames", "-z", base, "HEAD").split("\0") if p]
    metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--no-deps"))
    labels, plugins = labels_for(packages_from_metadata(metadata), changed, versions_since(base), dev_only(metadata))

    summary = f"Labels: {', '.join(sorted(labels)) or 'none'}\n\nPlugins affected ({len(plugins)}): {', '.join(sorted(plugins)) or 'none'}"
    print(summary)
    if path := os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(path, "a", encoding="utf-8") as out:
            out.write(summary + "\n")
    if args.pr is not None:
        apply(args.repository, args.pr, labels)
    return 0


if __name__ == "__main__":
    sys.exit(main())
