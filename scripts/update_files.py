#!/usr/bin/env python3
"""Builds the files that say which release of each plugin is the newest, and checks what is served (ADR 0020).

    scripts/update_files.py build <new folder> [--allow "open-gate open-lofi"]  # every file, checked
    scripts/update_files.py check <built folder>    # until they are what the internet gets

Run by updates.yml, which serves them as this repository's GitHub Pages: <repo>/latest.json for each
released plugin, and releases.json with every plugin's version. They are made from the releases
themselves each time, never from the last files, so running it again repairs anything. `build` stops,
so nothing is deployed and the old files stay, when a lookup fails, when a plugin would lose its file,
or when a version would go down and the newer release isn't marked as a pre-release, which is how one
is withdrawn. --allow names plugins that may do so anyway. Both read GitHub, `build` through gh
(GH_TOKEN). Runs on Python 3.10.
"""

import argparse
import json
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from hub_site import ADDRESS, fetch
from publish_site import OWNER, ROOT
from release_plan import VERSION, gh_json, releases_in

SOURCE = "open-plugins"
INDEX = "releases.json"
# Where each plugin is released (ADR 0020). One that isn't here is at "home": in its release home only.
# "both" is its release home and this repository, "here" this repository only. "archived" is this
# repository only too, for a plugin whose archived release home still has its older releases.
RELEASED = {
    "open-auto-filter": "archived",
    "open-auto-pitch": "archived",
    "open-bass-di-preamp": "here",
    "open-bass-pedalboard": "archived",
    "open-bitcrusher": "archived",
    "open-channel-strip": "archived",
    "open-chorus": "archived",
    "open-compressor": "archived",
    "open-convolution-reverb": "here",
    "open-correlation-meter": "here",
    "open-de-esser": "archived",
    "open-delay": "archived",
    "open-flanger": "archived",
    "open-gate": "archived",
    "open-guitar-tuner": "archived",
    "open-ir-loader": "archived",
    "open-key-detector": "archived",
    "open-level-rider": "here",
    "open-limiter": "archived",
    "open-lofi": "archived",
    "open-loudness-meter": "archived",
    "open-low-end-tools": "here",
    "open-metronome": "here",
    "open-multiband-compressor": "archived",
    "open-nam-player": "archived",
    "open-oscilloscope": "here",
    "open-pad-sampler": "archived",
    "open-parametric-eq": "archived",
    "open-phaser": "archived",
    "open-pitch-shifter": "archived",
    "open-pitch-to-midi": "archived",
    "open-reverb": "archived",
    "open-ring-modulator": "archived",
    "open-rotary-speaker": "here",
    "open-saturator": "archived",
    "open-soundfont-player": "here",
    "open-spectrum-analyzer": "archived",
    "open-step-sequencer": "archived",
    "open-stereo-expander": "archived",
    "open-stereo-scope": "archived",
    "open-transient-shaper": "archived",
    "open-tremolo": "archived",
    "open-utility": "archived",
    "open-vibrato": "archived",
    "open-wave-editor": "archived",
}
# The repositories each of those reads. The first one with the newest version is where its file points.
READS = {"home": ("home",), "both": ("here", "home"), "here": ("here",), "archived": ("here", "home")}
# The repositories a new release of each goes to. An archived one can be read but takes no release.
PUBLISHES = {**READS, "archived": ("here",)}
# Lookups at a time. GitHub allows 100.
WORKERS = 8


def numbers(version):
    return tuple(map(int, version.split(".")))


def public_repositories():
    """The names of the organisation's public repositories. A plugin without one has no release home."""
    return {r["name"] for page in gh_json("--paginate", "--slurp", f"orgs/{OWNER}/repos?type=public&per_page=100") for r in page}


def by_version(releases, prefix):
    """{version: release} for the tags that are exactly `prefix` and X.Y.Z. A draft isn't a release yet."""
    return {v: r for r in releases if not r["draft"] and r["tag_name"].startswith(prefix) and VERSION.fullmatch(v := r["tag_name"][len(prefix):])}


def newest(places):
    """(repository, version, release) of the newest release in `places`, a list of (repository, {version: release}).

    A version withdrawn in one place is withdrawn in all of them. None if nothing is left.
    """
    withdrawn = {v for _, releases in places for v, r in releases.items() if r["prerelease"]}
    left = [(repository, v, r) for repository, releases in places for v, r in releases.items() if v not in withdrawn]
    # max() keeps the first of two equal ones.
    return max(left, key=lambda found: numbers(found[1]), default=None)


def latest_json(repository, version, release):
    """What <repo>/latest.json says about a release."""
    files = []
    # The release home's own latest.json is for the old update check.
    for asset in sorted(release["assets"], key=lambda a: a["name"]):
        if asset["state"] != "uploaded" or asset["name"] == "latest.json":
            continue
        algorithm, _, digest = (asset.get("digest") or "").partition(":")
        if algorithm != "sha256" or not digest:
            raise SystemExit(f"{repository} {release['tag_name']}: GitHub gives no SHA-256 for {asset['name']}")
        files.append({"name": asset["name"], "url": asset["browser_download_url"], "size": asset["size"], "sha256": digest})
    if not files:
        raise SystemExit(f"{repository} {release['tag_name']} has no files")
    return {
        "version": version,
        "tag": release["tag_name"],
        # Written out, not taken from the API: the update check compares the whole address.
        "url": f"https://github.com/{OWNER}/{repository}/releases/tag/{release['tag_name']}",
        "published": release["published_at"],
        "files": files,
    }


def write_json(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def build(out, root=ROOT, released=RELEASED, allow=(), served=fetch, repositories=public_repositories, releases=releases_in):
    """Writes the files to `out`, a folder that doesn't exist yet. Returns {plugin: version}."""
    plugins = sorted(p.parent.name for p in (root / "plugins").glob("*/Cargo.toml"))
    if unknown := sorted({*released, *allow} - {*plugins}):
        raise SystemExit(f"No plugin {', '.join(unknown)} under plugins/")
    homes = repositories()
    here = releases(f"{OWNER}/{SOURCE}")

    def look_up(repo):
        places = []
        for place in READS[released.get(repo, "home")]:
            if place == "here":
                places.append((SOURCE, by_version(here, f"{repo}/v")))
            elif repo in homes:
                places.append((repo, by_version(releases(f"{OWNER}/{repo}"), "v")))
        return places

    with ThreadPoolExecutor(WORKERS) as pool:
        places = dict(zip(plugins, pool.map(look_up, plugins)))
    found = {repo: n for repo in plugins if (n := newest(places[repo]))}

    before = served(f"{SOURCE}/{INDEX}")
    wrong = []
    for repo, old in (json.loads(before) if before else {}).items():
        if repo in allow:
            continue
        if repo not in found:
            wrong.append(f"{repo} has a file now, for v{old}, and would lose it")
        elif numbers(found[repo][1]) < numbers(old) and not any(r["prerelease"] for _, rs in places[repo] if (r := rs.get(old))):
            wrong.append(f"{repo} would go down from v{old} to v{found[repo][1]}, and v{old} isn't marked as a pre-release")
    if wrong:
        raise SystemExit("\n".join(f"::error::{w}" for w in wrong) + "\nNothing was built. If this is meant, run updates.yml by hand with the plugin in `allow`.")
    if not found:
        raise SystemExit("::error::No plugin has a release, which can't be right")

    files = {repo: latest_json(*n) for repo, n in found.items()}
    versions = {repo: n[1] for repo, n in found.items()}
    out.mkdir(parents=True)
    for repo, value in files.items():
        write_json(out / repo / "latest.json", value)
    write_json(out / INDEX, versions)
    return versions


def check(built, served=fetch, attempts=50, sleep=time.sleep):
    """0 once every file is served as built, 1 if one still isn't at the end.

    Pages lets its cache keep a file for 10 minutes, so by default this tries for a little longer.
    """
    left = {p.relative_to(built).as_posix(): p.read_bytes() for p in sorted(built.rglob("*.json"))}
    total = len(left)
    for attempt in range(attempts):
        if attempt:
            sleep(15)
        for path, content in list(left.items()):
            try:
                if served(f"{SOURCE}/{path}") == content:
                    del left[path]
            except OSError as error:
                print(f"{ADDRESS}/{SOURCE}/{path}: {error}")
        if not left:
            print(f"All {total} files are served as built, under {ADDRESS}/{SOURCE}/")
            return 0
    for path in left:
        print(f"::error::{ADDRESS}/{SOURCE}/{path} isn't what was deployed")
    return 1


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("build", help="make every file and check them")
    p.add_argument("out", type=Path)
    p.add_argument("--allow", default="", help="plugins that may lose their file or go down a version, separated by spaces")
    p = commands.add_parser("check", help="wait until the files are served as built")
    p.add_argument("built", type=Path)
    args = parser.parse_args(argv)
    if args.command == "check":
        return check(args.built)
    versions = build(args.out, allow=args.allow.split())
    for repo, version in versions.items():
        print(f"{repo} {version}")
    print(f"Built the files of {len(versions)} plugins")
    return 0


if __name__ == "__main__":
    sys.exit(main())
