#!/usr/bin/env python3
"""List the family's released plugins that aren't in plugins.json (the release bot).

A plugin already in plugins.json needs nothing: the daily run releases the bundle with its new
version (ADR 0004). A released plugin that isn't there needs a row, with a display name and a
description, and its identities in the registry (ADR 0008) first.

Prints a JSON report and writes it to --report:
  {"new": [{"repo", "tag", "in_registry"}...]}

The released plugins come from the file open-plugins serves (find_releases.py), so a plugin with no
repository of its own is found too. Standard library only.
"""

import argparse
import json

from find_releases import released_versions

# Never in the bundle: this repository, and plugins kept private (Open Lo-fi).
SKIP = {"open-plugins-bundle", "open-lofi"}
REGISTRY = "docs/adr/0008-identity-registry.md"


def new_plugins(released, listed, registry):
    return [
        {"repo": repo, "tag": f"v{version}", "in_registry": f"| {repo} |" in registry}
        for repo, version in sorted(released.items())
        if repo not in SKIP and repo not in listed
    ]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--report", default="release-bot-report.json")
    args = ap.parse_args()

    with open("plugins.json", encoding="utf-8") as f:
        listed = {p["repo"] for p in json.load(f)}
    with open(REGISTRY, encoding="utf-8") as f:
        registry = f.read()

    report = {"new": new_plugins(released_versions(), listed, registry)}
    with open(args.report, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
