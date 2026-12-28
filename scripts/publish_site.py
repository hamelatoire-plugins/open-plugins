#!/usr/bin/env python3
"""Publishes a plugin's website to its release home's gh-pages branch (ADR 0007, ADR 0011).

    scripts/publish_site.py plan --base <rev>        # the sites a merge changed
    scripts/publish_site.py plan --plugin open-lofi  # one named plugin
    scripts/publish_site.py push open-lofi           # commit the site to gh-pages, if it differs
    scripts/publish_site.py wait open-lofi <commit>  # until GitHub Pages has deployed that commit

A site is plugins/<repo>/site/ plus the plugin's docs/screenshots images under screenshots/, as
the plugins' own Pages workflows assembled it. `push` adds one ordinary commit, never a forced
one. It lists the files it published in .published-files on the branch, and only ever replaces or
removes files on that list: anything else there stays, and a clash with one is an error. With
--github-output, `plan` writes `sites` (JSON), `any` and `hub`, and `push` writes `commit` (empty when
nothing changed) to $GITHUB_OUTPUT. The sites in HUB_SITES aren't pushed: the hub serves them, and
`hub` says when its workflow has to run (ADR 0016). Runs on Python 3.10.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OWNER = "hamelatoire-plugins"
BRANCH = "gh-pages"
MANIFEST = ".published-files"
# The plugins whose site the hub serves, from its own workflow (ADR 0016): every one that's live. A
# new plugin's site is added here when it should go live. Taking the last one off
# the list starts nothing: run the hub's Pages workflow by hand.
HUB_SITES = (
    "open-auto-filter",
    "open-auto-pitch",
    "open-bass-pedalboard",
    "open-bitcrusher",
    "open-channel-strip",
    "open-chorus",
    "open-compressor",
    "open-de-esser",
    "open-delay",
    "open-flanger",
    "open-formant-shifter",
    "open-gate",
    "open-guitar-tuner",
    "open-ir-loader",
    "open-key-detector",
    "open-limiter",
    "open-lofi",
    "open-loudness-meter",
    "open-multiband-compressor",
    "open-nam-player",
    "open-pad-sampler",
    "open-parametric-eq",
    "open-phaser",
    "open-pitch-shifter",
    "open-pitch-to-midi",
    "open-reverb",
    "open-ring-modulator",
    "open-saturator",
    "open-spectrum-analyzer",
    "open-step-sequencer",
    "open-stereo-expander",
    "open-stereo-scope",
    "open-transient-shaper",
    "open-tremolo",
    "open-utility",
    "open-vibrato",
    "open-wave-editor",
)
IMAGES = {".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg"}
SITE_PATH = re.compile(r"plugins/([^/]+)/(?:site|docs/screenshots)/")
NAME = re.compile(r"open-[a-z0-9-]+")
AUTHOR = ("github-actions[bot]", "41898282+github-actions[bot]@users.noreply.github.com")
# Reads the token from the environment when git asks, so it's never in an argument or a file.
CREDENTIALS = '!f() { echo username=x-access-token; echo "password=$GH_TOKEN"; }; f'


def output(**values):
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        for key, value in values.items():
            out.write(f"{key}={value}\n")


def changed_repos(paths):
    """The repositories whose site, or the screenshots it shows, is among the changed paths."""
    return sorted({m.group(1) for p in paths if (m := SITE_PATH.match(p))})


def hub_changed(repos, paths):
    """Whether the hub has to be built again: one of its sites changed, or the list did."""
    return bool(HUB_SITES) and (any(r in HUB_SITES for r in repos) or "scripts/publish_site.py" in paths)


def check_name(repo, root=ROOT):
    """`repo`, if it's a directory under plugins/. Compared with the listing, so no path gets through."""
    if not NAME.fullmatch(repo) or repo not in {p.name for p in (root / "plugins").iterdir() if p.is_dir()}:
        raise SystemExit(f"No plugin {repo!r} under plugins/")
    return repo


def gh_api(path):
    """The JSON at a GitHub API path, or None if there's nothing there."""
    result = subprocess.run(["gh", "api", path], capture_output=True, text=True)
    if result.returncode:
        if "HTTP 404" in result.stderr:
            return None
        raise SystemExit(f"gh api {path} failed: {result.stderr.strip()}")
    return json.loads(result.stdout)


def has_home(repo):
    return gh_api(f"repos/{OWNER}/{repo}") is not None


def plan(repos, app, root=ROOT, home=has_home):
    """(the repositories to publish, a notice for each one skipped)."""
    sites, notices = [], []
    for repo in repos:
        if not (root / "plugins" / repo / "site").is_dir():
            notices.append(f"{repo} has no site/ folder, so there's nothing to publish")
        elif not home(repo):
            notices.append(f"{repo} has no release home yet (ADR 0013), so its site isn't published")
        else:
            sites.append(repo)
    if sites and not app:
        notices.append("The release App isn't set up (the repository variable RELEASE_APP_CLIENT_ID is empty, ADR 0013), "
                       f"so these sites aren't published: {', '.join(sites)}. Once it is, run this workflow for each by hand")
        sites = []
    return sites, notices


def assemble(folder):
    """{path on the website: source file} for a plugin's folder."""
    site, shots = folder / "site", folder / "docs/screenshots"
    files = {p.relative_to(site).as_posix(): p for p in site.rglob("*") if p.is_symlink() or p.is_file()}
    if shots.is_dir():
        files.update({f"screenshots/{p.name}": p for p in shots.iterdir() if p.suffix.lower() in IMAGES})
    for path, source in files.items():
        if source.is_symlink():
            raise SystemExit(f"{source} is a symbolic link, which a website can't have")
        if path in (MANIFEST, ".nojekyll"):
            raise SystemExit(f"{source} has a name this script writes itself")
    if "index.html" not in files:
        raise SystemExit(f"{site} has no index.html")
    return files


def push(files, remote, message):
    """Commits `files` to the remote's gh-pages branch. Returns the commit, or None if nothing changed.

    Works on git's index alone, with no checkout, so nothing on the branch is ever written to disk.
    """
    with tempfile.TemporaryDirectory() as tmp:
        env = {**os.environ, "GIT_DIR": tmp, "GIT_TERMINAL_PROMPT": "0"}
        for role in ("AUTHOR", "COMMITTER"):
            env[f"GIT_{role}_NAME"], env[f"GIT_{role}_EMAIL"] = AUTHOR
        auth = ["-c", "credential.helper=", "-c", f"credential.helper={CREDENTIALS}"] if remote.startswith("https://github.com/") else []

        def git(*args, stdin=None):
            result = subprocess.run(["git", *auth, *args], env=env, input=stdin, capture_output=True)
            if result.returncode:
                raise SystemExit(f"git {args[0]} failed: {result.stderr.decode(errors='replace').strip()}")
            return result.stdout.decode()

        git("init", "--quiet", "--bare", tmp)
        ref = f"refs/heads/{BRANCH}"
        parent, there, ours = None, {}, set()
        if git("ls-remote", remote, ref):
            git("fetch", "--quiet", "--depth=1", remote, ref)
            parent = git("rev-parse", "FETCH_HEAD").strip()
            git("read-tree", parent)
            for line in git("ls-files", "--stage", "-z").split("\0")[:-1]:
                info, path = line.split("\t", 1)
                there[path] = info.split()[1]
            if MANIFEST in there:
                ours = {MANIFEST, *git("cat-file", "blob", there[MANIFEST]).splitlines()} & set(there)

        # .nojekyll: Pages serves the files as they are, as the old workflows did.
        blobs = {path: git("hash-object", "-w", "--no-filters", "--", str(source.resolve())).strip() for path, source in files.items()}
        blobs[".nojekyll"] = git("hash-object", "-w", "--stdin", stdin=b"").strip()
        blobs[MANIFEST] = git("hash-object", "-w", "--stdin", stdin="".join(f"{p}\n" for p in sorted(blobs)).encode()).strip()
        clashes = sorted(p for p, blob in blobs.items() if p in there and p not in ours and there[p] != blob)
        if clashes:
            raise SystemExit(f"{BRANCH} already has files this script didn't publish: {', '.join(clashes)}")

        # Mode 0 removes a file. --force-remove would need a checkout. Adding goes through
        # --cacheinfo instead, which refuses a file where the branch has a folder, or the reverse.
        gone = "".join(f"0 {'0' * 40}\t{path}\0" for path in sorted(ours - set(blobs)))
        git("update-index", "-z", "--index-info", stdin=gone.encode())
        for path, blob in sorted(blobs.items()):
            git("update-index", "--add", "--cacheinfo", f"100644,{blob},{path}")
        tree = git("write-tree").strip()
        if parent and tree == git("rev-parse", f"{parent}^{{tree}}").strip():
            return None
        commit = git("commit-tree", tree, *(["-p", parent] if parent else []), "-m", message).strip()
        # Not forced: if the branch moved since the fetch, this fails and changes nothing.
        git("push", "--quiet", remote, f"{commit}:{ref}")
        return commit


def deployment_state(repo, commit):
    """The state of the Pages deployment of `commit`, or None if there's none."""
    deployments = gh_api(f"repos/{OWNER}/{repo}/deployments?environment=github-pages&sha={commit}")
    if not deployments:
        return None
    statuses = gh_api(f"repos/{OWNER}/{repo}/deployments/{deployments[0]['id']}/statuses")
    return statuses[0]["state"] if statuses else "pending"


def wait(repo, commit, state=deployment_state, attempts=30, sleep=time.sleep):
    """0 once Pages serves `commit`, or with a warning if it doesn't in time; 1 if the deployment failed."""
    current = None
    for attempt in range(attempts):
        if attempt:
            sleep(10)
        current = state(repo, commit)
        if current == "success":
            print(f"Published https://{OWNER}.github.io/{repo}/")
            return 0
        if current in ("failure", "error"):
            print(f"::error::GitHub Pages failed to deploy {repo}'s site: see https://github.com/{OWNER}/{repo}/deployments")
            return 1
    print(f"::warning::{repo}'s site is on its {BRANCH} branch, but Pages hasn't deployed it (state: {current or 'none'}). "
          f"Check in {OWNER}/{repo} that Pages deploys from {BRANCH} and that the github-pages environment allows that branch (ADR 0007)")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("plan", help="which sites to publish; reads RELEASE_APP_CLIENT_ID")
    group = p.add_mutually_exclusive_group(required=True)
    group.add_argument("--base", help="the commit before the merge")
    group.add_argument("--plugin", help="one plugin's repository name")
    p.add_argument("--github-output", action="store_true")
    p = commands.add_parser("push", help="publish one site; reads GH_TOKEN")
    p.add_argument("repo")
    p.add_argument("--remote", help="push here instead of the release home, to try it out")
    p.add_argument("--github-output", action="store_true")
    p = commands.add_parser("wait", help="wait for GitHub Pages to deploy a commit")
    p.add_argument("repo")
    p.add_argument("commit")
    args = parser.parse_args(argv)

    git = lambda *cmd: subprocess.run(["git", "-C", str(ROOT), *cmd], check=True, capture_output=True, text=True).stdout
    if args.command == "plan":
        app, changed = os.environ.get("RELEASE_APP_CLIENT_ID"), []
        if args.plugin is not None:
            repos = [check_name(args.plugin)]
        else:
            # --no-renames, so a file moved out of a site still counts as a change to it.
            changed = git("diff", "--name-only", "--no-renames", "-z", args.base, "HEAD", "--").split("\0")
            # A plugin's folder that has gone altogether has no site to publish.
            repos = [r for r in changed_repos(changed) if (ROOT / "plugins" / r).is_dir()]
        hub = hub_changed(repos, changed)
        sites, notices = plan([check_name(r) for r in repos if r not in HUB_SITES], app)
        if hub and not app:
            notices.append("The release App isn't set up, so the hub isn't told: run its Pages workflow by hand (ADR 0016)")
            hub = False
        for notice in notices:
            print(f"::notice::{notice}")
        print(f"Sites to publish: {', '.join(sites) or 'none'}. Build the hub: {'yes' if hub else 'no'}")
        if args.github_output:
            output(sites=json.dumps(sites), any="true" if sites else "false", hub="true" if hub else "false")
        return 0

    repo = check_name(args.repo)
    if args.command == "wait":
        return wait(repo, args.commit)
    folder = ROOT / "plugins" / repo
    commit = None
    if not (folder / "site").is_dir():
        print(f"::notice::{repo} has no site/ folder, so there's nothing to publish")
    else:
        source = git("rev-parse", "HEAD").strip()
        message = f"Publish the site from {OWNER}/open-plugins@{source[:7]}\n\nhttps://github.com/{OWNER}/open-plugins/tree/{source}/plugins/{repo}/site"
        commit = push(assemble(folder), args.remote or f"https://github.com/{OWNER}/{repo}.git", message)
        print(f"Pushed {commit} to {BRANCH}" if commit else f"{repo}'s site is already published: nothing changed")
    if args.github_output:
        output(commit=commit or "")
    return 0


if __name__ == "__main__":
    sys.exit(main())
