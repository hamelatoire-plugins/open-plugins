#!/usr/bin/env python3
"""Stamps release versions into the plugins' Cargo.toml before CI builds them (ADR 0008).

    scripts/set_version.py open-tilt-eq 0.2.0
    scripts/set_version.py --releases "$RELEASES"   # every plugin in the release plan's JSON

The plugins report CARGO_PKG_VERSION to the host, so this keeps each in step with its release.
It changes only the version: the file keeps its line endings, on Windows too. Runs on Python 3.10.
"""

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def set_version(repo, version, root=ROOT):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"Not a version: {version!r}")
    folder = root / "plugins" / repo
    # A crate inside the plugin's folder, such as a desktop app, is released with it.
    for path in [folder / "Cargo.toml", *sorted(folder.glob("*/Cargo.toml"))]:
        stamp(path, version)
    print(f"{repo}: version set to {version}")


def stamp(path, version):
    # As bytes, because text mode would rewrite the line endings.
    text = path.read_bytes().decode("utf-8")
    # Only the package's own version: the first `version =` line under [package].
    new, count = re.subn(r'(\[package\][^\[]*?\nversion = )"[^"]*"', rf'\g<1>"{version}"', text, count=1)
    if count != 1:
        sys.exit(f"No [package] version in {path}")
    path.write_bytes(new.encode("utf-8"))


def main(argv=None, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("repo", nargs="?")
    parser.add_argument("version", nargs="?")
    parser.add_argument("--releases", help="the release plan's JSON")
    args = parser.parse_args(argv)
    if (args.releases is None) == (args.version is None):
        parser.error("give a repository and a version, or --releases")
    releases = [(args.repo, args.version)] if args.releases is None else [(r["repo"], r["version"]) for r in json.loads(args.releases)]
    for repo, version in releases:
        set_version(repo, version, root)
    return 0


if __name__ == "__main__":
    sys.exit(main())
