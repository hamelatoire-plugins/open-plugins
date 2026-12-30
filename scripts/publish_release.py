#!/usr/bin/env python3
"""Publishes one plugin's release in its release home, here, or both, and tags this repository (ADR 0007, ADR 0008, ADR 0020).

    scripts/publish_release.py publish --repo open-tilt-eq --version 0.2.0 --title "Open Tilt EQ" \\
        --assets release/open-tilt-eq --home hamelatoire-plugins/open-tilt-eq --source hamelatoire-plugins/open-plugins
    scripts/publish_release.py tag --repo open-tilt-eq --version 0.2.0
    scripts/publish_release.py here --repo open-tilt-eq --version 0.2.0 --title "Open Tilt EQ" \\
        --assets release/open-tilt-eq --source hamelatoire-plugins/open-plugins [--check] [--github-output]

`here` does nothing for a plugin that RELEASED in scripts/update_files.py doesn't list as released
here. With --check it changes nothing, and stops if this repository couldn't take the release: run
that first, so a release never goes up in one place only for a reason that was there all along.
With --github-output it also writes `home`, true or false, to $GITHUB_OUTPUT: whether the plugin
is published in a release home at all. `publish` refuses one that isn't.

All are safe to run again on the same commit. The release notes hold a line, invisible on the
page, with this repository and the full commit the release was built from. A release that is
already published is accepted only if it has that line for this commit and every asset this run
would publish; anything else with the same version stops the job, and nothing is ever overwritten.
A version older than the newest one there stops it too, such as a mistyped tag.
A lookup that fails stops the job too: it doesn't mean there is nothing there. `publish` needs
GH_TOKEN for the release home, `here` one for this repository, `tag` a checkout that can push. Runs on Python 3.10.
"""

import argparse
import os
import re
import sys
import tempfile
from pathlib import Path

from check_assets import main as check_assets
from release_plan import VERSION, built_from, releases_in, run, source_line
from update_files import PUBLISHES, RELEASED

NOTES_LIMIT = 50


def link_pull_request(subject, source):
    """Links a trailing (#25) to `source`: in the release home, #25 is another pull request."""
    return re.sub(r"\(#(\d+)\)$", rf"([{source}#\1](https://github.com/{source}/pull/\1))", subject)


def change(subject, body):
    """A commit's line in the notes: a merge commit GitHub named after its branch gives its pull request's title."""
    merge = re.fullmatch(r"Merge pull request #(\d+) from \S+", subject)
    return f"{body.strip().splitlines()[0]} (#{merge[1]})" if merge and body.strip() else subject


def notes(repo, source, commit, commits, made_here):
    """The release notes. `commits` are (commit, subject); `made_here` the commits merged in this repository.

    A commit that moved in with its plugin has the release home's own numbers, so it's left as it is.
    """
    lines = [
        source_line(source, commit),
        f"Built from [{source}@{commit[:7]}](https://github.com/{source}/tree/{commit}/plugins/{repo}), "
        "where this plugin's source now lives.",
        "",
        "## Changes",
        "",
    ]
    lines += [f"- {link_pull_request(s, source) if c in made_here else s}" for c, s in commits]
    return "\n".join(lines) + "\n"


def problems(release, source, commit, assets):
    """Why the published `release` isn't this one, complete. Empty if it is."""
    if not built_from(release, source, commit):
        return [f"its notes don't say it was built from {source}@{commit}"]
    uploaded = {a["name"] for a in release["assets"] if a["state"] == "uploaded"}
    return [f"it has no {name}" for name in sorted(set(assets) - uploaded)]


def newest(versions):
    """The newest of some X.Y.Z versions, or None. Anything else in the list is ignored."""
    return max((v for v in versions if VERSION.fullmatch(v)), key=lambda v: tuple(map(int, v.split("."))), default=None)


def tag_commit(tag):
    """The commit `tag` names on origin, or None if origin has no such tag."""
    ref = f"refs/tags/{tag}"
    refs = dict(reversed(line.split("\t")) for line in run("git", "ls-remote", "origin", ref, ref + "^{}").splitlines())
    # An annotated tag has its own hash, and its commit under ^{}.
    return refs.get(ref + "^{}") or refs.get(ref)


def check_tag(tag, commit):
    """Whether `tag` is already on origin. Stops if it names another commit."""
    existing = tag_commit(tag)
    if existing not in (None, commit):
        sys.exit(f"::error::{tag} already names {existing}, not {commit}. Nothing was changed.")
    return existing is not None


def write_notes(repo, version, source, commit):
    tags = run("git", "tag", "--list", f"{repo}/v*").split()
    as_numbers = lambda v: tuple(map(int, v.split(".")))
    older = [v for t in tags if VERSION.fullmatch(v := t[len(repo) + 2:]) and as_numbers(v) < as_numbers(version)]
    previous = newest(older)
    span = f"{repo}/v{previous}..HEAD" if previous else "HEAD"

    def log(*options):
        entries = run("git", "log", "-z", *options, "--format=%H%x09%s%x09%b", span, "--", f"plugins/{repo}").split("\0")
        return [(commit, change(*rest)) for commit, *rest in (e.split("\t", 2) for e in entries if e)]

    # main's first parents are the pull requests merged here, one commit each, whether merged or
    # squashed. The commits inside a merged one are left out: its title stands for them.
    merged = log("--first-parent")
    # A moved plugin's own history doesn't descend from this repository's first commit.
    start = run("git", "rev-list", "--first-parent", "--max-parents=0", "HEAD").strip()
    made_here = {start, *run("git", "rev-list", "--ancestry-path", f"{start}..HEAD").split()}
    moved_in = [entry for entry in log() if entry[0] not in made_here]
    return notes(repo, source, commit, (merged + moved_in)[:NOTES_LIMIT], made_here)


def ready(where, prefix, args, commit, names):
    """Whether this release still has to be published in the repository `where`, tagged `prefix` and the version.

    False if it's already there, complete and from this commit. Stops if it can't be published.
    """
    releases = releases_in(where)
    tag = f"{prefix}{args.version}"
    same = [r for r in releases if r["tag_name"] == tag]
    if any(r["draft"] for r in same):
        sys.exit(f"::error::{where} has an unpublished draft of {tag}, probably from an upload that stopped half-way. "
                 "Delete the draft there, then rerun this job.")
    if same:
        wrong = problems(same[0], args.source, commit, names)
        if wrong:
            sys.exit(f"::error::{where} already has {tag}, and it isn't this release: {'; '.join(wrong)}. Nothing was changed. "
                     "If another commit took the version, make sure that commit's run has tagged this repository, then re-run all jobs here.")
        print(f"{where} already has {tag}, complete and built from {commit}: nothing to publish")
        return False

    published = {r["tag_name"][len(prefix):]: r for r in releases if r["tag_name"].startswith(prefix) and not r["prerelease"]}
    previous = newest(published)
    if previous is None:
        print(f"No earlier release in {where}")
    elif newest([previous, args.version]) == previous:
        sys.exit(f"::error::{where} already has {prefix}{previous}, which is newer than {tag}. Nothing was published. "
                 "Release a higher version, or installed copies would never be told of this one.")
    elif check_assets([previous, args.version, *(a["name"] for a in published[previous]["assets"]), "--", *names]):
        sys.exit(1)
    return True


def create(where, tag, args, commit, files, *options):
    with tempfile.TemporaryDirectory() as tmp:
        notes_file = Path(tmp) / "notes.md"
        notes_file.write_text(write_notes(args.repo, args.version, args.source, commit), encoding="utf-8")
        print(run("gh", "release", "create", tag, *map(str, files), "-R", where,
                  "--title", f"{args.title} v{args.version}", "--notes-file", str(notes_file), *options).strip())


def assets(args):
    files = sorted(p for p in args.assets.iterdir() if p.is_file()) if args.assets.is_dir() else []
    if not files:
        sys.exit(f"::error::No assets in {args.assets}")
    return files


def places(repo):
    """Where `repo` is published: "home", "here" or both."""
    return PUBLISHES[RELEASED.get(repo, "home")]


def publish(args):
    if "home" not in places(args.repo):
        sys.exit(f"::error::{args.repo} is released in this repository only (RELEASED in scripts/update_files.py). Nothing was published.")
    commit = run("git", "rev-parse", "HEAD").strip()
    files = assets(args)
    check_tag(f"{args.repo}/v{args.version}", commit)
    if ready(args.home, "v", args, commit, [p.name for p in files]):
        create(args.home, f"v{args.version}", args, commit, files)
    return 0


def publish_here(args):
    """The release in this repository, on the tag it already has, for a plugin that is released here."""
    if args.github_output:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write(f"home={'true' if 'home' in places(args.repo) else 'false'}\n")
    if "here" not in places(args.repo):
        print(f"{args.repo} is released in its release home only (RELEASED in scripts/update_files.py)")
        return 0
    commit = run("git", "rev-parse", "HEAD").strip()
    # latest.json is for the old update check, and names the release home.
    files = [p for p in assets(args) if p.name != "latest.json"]
    tag = f"{args.repo}/v{args.version}"
    tagged = check_tag(tag, commit)
    if not ready(args.source, f"{args.repo}/v", args, commit, [p.name for p in files]):
        return 0
    if args.check:
        print(f"{args.source} can take {tag}")
        return 0
    if not tagged:
        sys.exit(f"::error::{args.source} has no tag {tag} yet. Nothing was published.")
    # Never GitHub's "Latest", which is one per repository, whatever the plugin.
    create(args.source, tag, args, commit, files, "--verify-tag", "--latest=false")
    return 0


def tag_here(args):
    commit = run("git", "rev-parse", "HEAD").strip()
    tag = f"{args.repo}/v{args.version}"
    if check_tag(tag, commit):
        print(f"{tag} already names {commit}")
    else:
        run("git", "push", "origin", f"{commit}:refs/tags/{tag}")
        print(f"Tagged {commit} {tag}")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    for name, function in (("publish", publish), ("tag", tag_here), ("here", publish_here)):
        command = commands.add_parser(name)
        command.set_defaults(function=function)
        command.add_argument("--repo", required=True, help="the plugin's directory under plugins/")
        command.add_argument("--version", required=True)
        if name != "tag":
            command.add_argument("--title", required=True, help="the plugin's name")
            command.add_argument("--assets", type=Path, required=True, help="the folder with the release's files")
            command.add_argument("--source", required=True, help="this repository, <owner>/<repo>")
        if name == "publish":
            command.add_argument("--home", required=True, help="the release home, <owner>/<repo>")
        if name == "here":
            command.add_argument("--check", action="store_true", help="only check that it can be published")
            command.add_argument("--github-output", action="store_true", help="write whether it has a release home to publish in")
    args = parser.parse_args(argv)
    if not VERSION.fullmatch(args.version):
        sys.exit(f"::error::Not a version: {args.version}")
    return args.function(args)


if __name__ == "__main__":
    sys.exit(main())
