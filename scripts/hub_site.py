#!/usr/bin/env python3
"""Builds the hub's website with the moved plugins' sites in it, and checks what is served (ADR 0016).

    scripts/hub_site.py build <hub checkout> <new folder>  # the whole website, checked
    scripts/hub_site.py check <built folder>               # until its pages are what the internet gets

Run by the hub repository's pages.yml, which checks this repository out beside its own. The sites
are the ones HUB_SITES names in publish_site.py, each in a folder with the plugin's name. `build`
stops, so nothing is deployed, when a page is missing, two things want one path, the website is
too big, or a site the hub serves now would vanish while its plugin's own Pages is off. Both read
GitHub through gh (GH_TOKEN). Runs on Python 3.10.
"""

import argparse
import json
import shutil
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

from publish_site import HUB_SITES, OWNER, ROOT, assemble, check_name, gh_api

ADDRESS = f"https://{OWNER}.github.io"
# Served with the website, so the next build knows which sites the hub has now.
SITES_FILE = "hub-sites.json"
# GitHub allows 1 GB a website.
MAX_BYTES = 800_000_000


def fetch(path):
    """The bytes served at a path of the hub, or None if there's nothing there. Any other failure is an error."""
    try:
        with urllib.request.urlopen(f"{ADDRESS}/{path}", timeout=30) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def has_own_pages(repo):
    """Whether the plugin's release home has Pages on, and so serves the address in place of the hub."""
    return bool((gh_api(f"repos/{OWNER}/{repo}") or {}).get("has_pages"))


def build(hub, out, sites=HUB_SITES, root=ROOT, served=fetch, own_pages=has_own_pages, limit=MAX_BYTES):
    """Writes the website to `out`, a folder that doesn't exist yet."""
    if not (hub / "index.html").is_file():
        raise SystemExit(f"{hub} has no index.html")
    if links := [p for p in hub.rglob("*") if p.is_symlink() and ".git" not in p.relative_to(hub).parts]:
        raise SystemExit(f"{links[0]} is a symbolic link, which a website can't have")
    # On some disks Open-Lofi and open-lofi are one folder.
    taken = {p.name.lower() for p in hub.iterdir()}
    if SITES_FILE in taken:
        raise SystemExit(f"The hub has a {SITES_FILE}, which this script writes itself")

    before = served(SITES_FILE)
    gone = [repo for repo in (json.loads(before) if before else []) if repo not in sites and not own_pages(repo)]
    if gone:
        raise SystemExit(f"The hub serves {', '.join(gone)} now, this build doesn't, and their own Pages is off, so their addresses would stop working")

    shutil.copytree(hub, out, ignore=shutil.ignore_patterns(".git", ".github"))
    for repo in sites:
        check_name(repo, root)
        if repo in taken:
            raise SystemExit(f"The hub has its own {repo}, where the plugin's site goes")
        for path, source in assemble(root / "plugins" / repo).items():
            target = out / repo / path
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
    (out / SITES_FILE).write_text(json.dumps(sorted(sites)) + "\n", encoding="utf-8")

    size = sum(p.stat().st_size for p in out.rglob("*") if p.is_file())
    if size > limit:
        raise SystemExit(f"The website is {size:,} bytes, over the {limit:,} allowed here (GitHub allows 1 GB)")
    return size


def check(built, served=fetch, own_pages=has_own_pages, attempts=50, sleep=time.sleep):
    """0 once the hub's page and every site's page are served as built, 1 if one still isn't at the end.

    Pages lets its cache keep a page for 10 minutes, so by default this tries for a little longer.
    """
    sites = json.loads((built / SITES_FILE).read_text(encoding="utf-8"))
    left = {path: (built / path / "index.html").read_bytes() for path in ["", *(f"{repo}/" for repo in sites)]}
    for attempt in range(attempts):
        if attempt:
            sleep(15)
        for path, page in list(left.items()):
            try:
                if served(path) == page:
                    print(f"Served as built: {ADDRESS}/{path}")
                    del left[path]
            except OSError as error:
                print(f"{ADDRESS}/{path}: {error}")
        # A plugin whose own Pages is still on serves its own copy, which can be an older one.
        for path in [p for p in left if p and own_pages(p.rstrip("/"))]:
            print(f"::notice::{ADDRESS}/{path} is still served by the plugin's own Pages, so the hub's copy isn't checked")
            del left[path]
        if not left:
            return 0
    for path in left:
        print(f"::error::{ADDRESS}/{path} isn't what was deployed. To undo, revert the pull request that changed it (ADR 0016)")
    return 1


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("build", help="put the website together and check it")
    p.add_argument("hub", type=Path)
    p.add_argument("out", type=Path)
    p = commands.add_parser("check", help="wait until the website is served as built")
    p.add_argument("built", type=Path)
    args = parser.parse_args(argv)
    if args.command == "check":
        return check(args.built)
    size = build(args.hub, args.out)
    print(f"Built the hub with {len(HUB_SITES)} plugin sites, {size:,} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
