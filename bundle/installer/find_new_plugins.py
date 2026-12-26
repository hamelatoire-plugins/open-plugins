#!/usr/bin/env python3
"""List the family's released plugins that aren't in plugins.json (the release bot).

A plugin already in plugins.json needs nothing: the daily run releases the bundle with its new
version (ADR 0004). A released plugin that isn't there needs a row, with a display name and a
description, and its identities in the registry (ADR 0008) first.

Prints a JSON report and writes it to --report:
  {"new": [{"repo", "tag", "in_registry"}...]}

Needs the gh CLI, authenticated (GH_TOKEN). Standard library only.
"""

import argparse
import json
import subprocess

ORG = "hamelatoire-plugins"
# Never in the bundle: this repository, and plugins kept private (Open Lo-fi).
SKIP = {"open-plugins-bundle", "open-lofi"}
REGISTRY = "docs/adr/0008-identity-registry.md"


def gh_json(*args):
    out = subprocess.run(["gh", *args], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--report", default="release-bot-report.json")
    args = ap.parse_args()

    with open("plugins.json", encoding="utf-8") as f:
        listed = {p["repo"] for p in json.load(f)}
    with open(REGISTRY, encoding="utf-8") as f:
        registry = f.read()

    repos = gh_json(
        "repo", "list", ORG, "--limit", "500", "--visibility", "public", "--no-archived",
        "--json", "name",
    )
    new = []
    for name in sorted(r["name"] for r in repos):
        if not name.startswith("open-") or name in SKIP or name in listed:
            continue
        try:
            tag = gh_json("api", f"repos/{ORG}/{name}/releases/latest")["tag_name"]
        except subprocess.CalledProcessError:
            continue  # no release yet: it joins with its first one
        new.append({"repo": name, "tag": tag, "in_registry": f"| {name} |" in registry})

    report = {"new": new}
    with open(args.report, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
