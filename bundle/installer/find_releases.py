#!/usr/bin/env python3
"""Look up the newest release of every plugin in the bundle, from the files open-plugins serves.

    python3 installer/find_releases.py build/releases.json [--manifest manifest.json]

Writes {"open-gate": {"version", "tag", "url", "published", "files": [{"name", "url", "size", "sha256"}...]}...},
one entry for each plugin in plugins.json that has a release, each its latest.json as served. The
build scripts download exactly these files and check them, so every installer of a run holds the
same releases. --manifest also writes their versions as {"open-gate": "v0.7.1"...} (ADR 0004).

https://hamelatoire-plugins.github.io/open-plugins/releases.json says which plugins are released. A
plugin that isn't in it is left out with a warning. A lookup that fails stops everything, so a
network fault can't drop a plugin from the bundle. Standard library only.
"""

import argparse
import json
import re
import sys
import time
import urllib.request
from pathlib import Path

ORG = "hamelatoire-plugins"
UPDATES = f"https://{ORG}.github.io/open-plugins"
DOWNLOADS = f"https://github.com/{ORG}/"
ROOT = Path(__file__).resolve().parent.parent


def fetch(path, attempts=3, wait=5):
    """The JSON at `path` under UPDATES. Tries again after a fault, then raises it."""
    request = urllib.request.Request(f"{UPDATES}/{path}", headers={"User-Agent": "open-plugins-bundle"})
    for attempt in range(1, attempts + 1):
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                return json.load(response)
        except (OSError, ValueError):
            if attempt == attempts:
                raise
            time.sleep(wait)


def released_versions(fetch=fetch):
    """{plugin: version} for every released plugin of the family."""
    versions = fetch("releases.json")
    if not isinstance(versions, dict) or not versions:
        raise ValueError("releases.json lists no plugin, which can't be right")
    return versions


def check(repo, release):
    """Stops on a file the build scripts couldn't use."""
    if not re.fullmatch(r"\d+\.\d+\.\d+", release["version"]):
        raise ValueError(f"{repo}: not a version: {release['version']}")
    if not release["files"]:
        raise ValueError(f"{repo} v{release['version']} has no files")
    for file in release["files"]:
        if not file["url"].startswith(DOWNLOADS) or not re.fullmatch(r"[0-9a-f]{64}", file["sha256"]):
            raise ValueError(f"{repo} v{release['version']}: {file['name']} has an unexpected address or checksum")
    return release


def find(repos, fetch=fetch):
    released = released_versions(fetch)
    found = {}
    for repo in repos:
        if repo in released:
            found[repo] = check(repo, fetch(f"{repo}/latest.json"))
        else:
            print(f"::warning::{repo} has no release yet, so it isn't in the bundle.", file=sys.stderr)
    if not found:
        raise ValueError("No plugin in plugins.json has a release, so there is nothing to bundle")
    return found


def manifest(found):
    return {repo: f"v{release['version']}" for repo, release in found.items()}


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("out", type=Path)
    ap.add_argument("--manifest", type=Path)
    args = ap.parse_args(argv)
    plugins = json.loads((ROOT / "plugins.json").read_text(encoding="utf-8"))
    try:
        found = find([p["repo"] for p in plugins])
    except (OSError, ValueError, KeyError, TypeError) as error:
        sys.exit(f"::error::The plugins' releases couldn't be read from {UPDATES}: {error!r}")
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(found, indent=2) + "\n", encoding="utf-8")
    if args.manifest:
        args.manifest.write_text(json.dumps(manifest(found)) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
