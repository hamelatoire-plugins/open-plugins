#!/usr/bin/env python3
"""Whether a run of bundle.yml builds and releases the bundle, and as which version (ADR 0011).

    scripts/bundle_release.py --manifest manifest.json [--github-output]

--manifest is the plugins' newest versions, from bundle/installer/find_releases.py. The rest comes
from the variables GitHub sets for the run:

- A push to main releases if it changed the bundle's own files and its pull request has a
  release:patch, minor or major label. On another plugin's pull request the label is that plugin's.
  Without one it builds nothing itself: bundle.yml starts a run with BUILD_ONLY set to "true".
- The daily run, and a manual run on main, release a patch if the plugins' versions differ from
  the manifest.json of the newest bundle. updates.yml starts such a run after every plugin release,
  with ONLY_IF_CHANGED set to "true", so it builds nothing if they don't.
- A pull request, a manual run on another branch, and any run with BUILD_ONLY only build.

A run that releases nothing has the newest bundle's version, so the next release updates its installers.

Nothing is released unless BUNDLE_RELEASES_HERE is "true", the repository variable the owner sets
once open-plugins-bundle's own workflows are off, so two places never publish. Until the first
release here, the newest bundle is the one in that repository. A lookup that fails stops the run:
read as "no bundle yet", it would release for nothing.
"""

import argparse
import json
import os
import re
import sys
from pathlib import Path

from release_plan import LEVELS, VERSION, merged_labels, releases_in, run

BUNDLE = "open-plugins-bundle"
OLD_HOME = f"hamelatoire-plugins/{BUNDLE}"
# The files whose change can release the bundle. bundle.yml's push and pull_request paths are the same.
BUNDLE_FILES = re.compile(r"bundle/(?!.*\.md$).+|scripts/bundle_release\.py|\.github/workflows/bundle\.yml")


def bundles(releases, prefix):
    """The published bundles in `releases` as [((major, minor, patch), release)], oldest first."""
    found = [(tuple(map(int, m.groups())), r) for r in releases if not r["draft"] and r["tag_name"].startswith(prefix)
             and (m := VERSION.fullmatch(r["tag_name"][len(prefix):]))]
    return sorted(found, key=lambda pair: pair[0])


def newest_bundle(repository, releases=releases_in):
    """(the repository it's in, the highest version used, the tag of the newest one not withdrawn)."""
    for place, prefix in ((repository, f"{BUNDLE}/v"), (OLD_HOME, "v")):
        if found := bundles(releases(place), prefix):
            kept = [r["tag_name"] for _, r in found if not r["prerelease"]]
            if not kept:
                raise SystemExit(f"::error::Every bundle in {place} is marked as a pre-release, so there is none to compare with")
            return place, found[-1][0], kept[-1]
    raise SystemExit("::error::No bundle was found, here or in its old repository")


def bump(version, level):
    major, minor, patch = version
    return {"major": f"{major + 1}.0.0", "minor": f"{major}.{minor + 1}.0", "patch": f"{major}.{minor}.{patch + 1}"}[level]


def decide(event, ref, enabled, last, labels=(), changed=False, tagged=False,
           only_if_changed=False, build_only=False):
    """{"version", "release", "build"} for a run. `tagged`: a bundle was already released from this commit."""
    on_main = ref == "refs/heads/main"
    level = next((lv for lv in LEVELS if f"release:{lv}" in labels), None) if event == "push" else None
    wanted = on_main and (level is not None and not tagged if event == "push"
                          else changed and event in ("schedule", "workflow_dispatch"))
    wanted = wanted and not build_only
    release = wanted and enabled
    if wanted and not enabled:
        print("::notice::This run would release the bundle, but BUNDLE_RELEASES_HERE isn't true (ADR 0011)", file=sys.stderr)
    return {"version": bump(last, level or "patch") if release else ".".join(map(str, last)), "release": release,
            "build": release or event == "pull_request" or (event == "workflow_dispatch" and (changed or not only_if_changed))}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--github-output", action="store_true")
    args = parser.parse_args(argv)

    event, ref, repository = (os.environ[k] for k in ("GITHUB_EVENT_NAME", "GITHUB_REF", "GITHUB_REPOSITORY"))
    place, last, tag = newest_bundle(repository)
    previous = json.loads(run("gh", "release", "download", tag, "--repo", place, "--pattern", "manifest.json", "--output", "-"))
    manifest = json.loads(args.manifest.read_text(encoding="utf-8"))
    changed = {repo: (previous.get(repo), manifest.get(repo)) for repo in sorted(previous.keys() | manifest.keys())
               if previous.get(repo) != manifest.get(repo)}
    print(f"Newest bundle: {tag} in {place}", file=sys.stderr)
    for repo, (old, new) in changed.items():
        print(f"  {repo}: {old or 'not in it'} -> {new or 'gone'}", file=sys.stderr)

    labels, tagged = (), False
    if event == "push" and any(map(BUNDLE_FILES.fullmatch, run("git", "diff", "--name-only", os.environ["BEFORE"], "HEAD").splitlines())):
        labels = merged_labels(repository, os.environ["GITHUB_SHA"]) or ()
        tagged = bool(run("git", "tag", "--points-at", "HEAD", "--list", f"{BUNDLE}/v*").split())
    result = decide(event, ref, os.environ.get("BUNDLE_RELEASES_HERE") == "true", last, labels, bool(changed), tagged,
                    os.environ.get("ONLY_IF_CHANGED") == "true", os.environ.get("BUILD_ONLY") == "true")

    print(json.dumps(result))
    if args.github_output:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            for key, value in result.items():
                out.write(f"{key}={value if isinstance(value, str) else str(value).lower()}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
