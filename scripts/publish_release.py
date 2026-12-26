#!/usr/bin/env python3
"""Publishes one plugin's release in its release home, then tags this repository (ADR 0007, ADR 0008).

    scripts/publish_release.py publish --repo open-tilt-eq --version 0.2.0 --title "Open Tilt EQ" \\
        --assets release/open-tilt-eq --home hamelatoire-plugins/open-tilt-eq --source hamelatoire-plugins/open-plugins
    scripts/publish_release.py tag --repo open-tilt-eq --version 0.2.0

Both are safe to run again on the same commit. The release notes hold a line, invisible on the
page, with this repository and the full commit the release was built from. A release that is
already published is accepted only if it has that line for this commit and every asset this run
would publish; anything else with the same version stops the job, and nothing is ever overwritten.
A version older than the release home's newest stops it too, such as a mistyped tag.
A lookup that fails stops the job too: it doesn't mean there is nothing there. `publish` needs
GH_TOKEN for the release home, `tag` a checkout that can push. Runs on Python 3.10.
"""

import argparse
import re
import sys
import tempfile
from pathlib import Path

from check_assets import main as check_assets
from release_plan import VERSION, gh_json, run

NOTES_LIMIT = 50


def source_line(source, commit):
    """The line of the release notes that says which commit a release was built from."""
    return f"<!-- built-from: {source}@{commit} -->"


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
    built_from = [line for line in (release.get("body") or "").splitlines() if line.startswith("<!-- built-from: ")]
    if built_from != [source_line(source, commit)]:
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


def publish(args):
    commit = run("git", "rev-parse", "HEAD").strip()
    files = sorted(p for p in args.assets.iterdir() if p.is_file()) if args.assets.is_dir() else []
    if not files:
        sys.exit(f"::error::No assets in {args.assets}")
    names = [p.name for p in files]
    check_tag(f"{args.repo}/v{args.version}", commit)

    # Every release, drafts included. A repository with none answers with an empty list, so an
    # error is always an error.
    releases = [r for page in gh_json("--paginate", "--slurp", f"repos/{args.home}/releases?per_page=100") for r in page]
    tag = f"v{args.version}"
    same = [r for r in releases if r["tag_name"] == tag]
    if any(r["draft"] for r in same):
        sys.exit(f"::error::{args.home} has an unpublished draft of {tag}, probably from an upload that stopped half-way. "
                 "Delete the draft there, then rerun this job.")
    if same:
        wrong = problems(same[0], args.source, commit, names)
        if wrong:
            sys.exit(f"::error::{args.home} already has {tag}, and it isn't this release: {'; '.join(wrong)}. Nothing was changed. "
                     "If another commit took the version, make sure that commit's run has tagged this repository, then re-run all jobs here.")
        print(f"{args.home} already has {tag}, complete and built from {commit}: nothing to publish")
        return 0

    published = {r["tag_name"][1:]: r for r in releases if r["tag_name"].startswith("v") and not r["prerelease"]}
    previous = newest(published)
    if previous is None:
        print(f"No earlier release in {args.home}")
    elif newest([previous, args.version]) == previous:
        sys.exit(f"::error::{args.home} already has v{previous}, which is newer than {tag}. Nothing was published. "
                 "Release a higher version, or installed copies would never be told of this one.")
    elif check_assets([previous, args.version, *(a["name"] for a in published[previous]["assets"]), "--", *names]):
        return 1

    with tempfile.TemporaryDirectory() as tmp:
        notes_file = Path(tmp) / "notes.md"
        notes_file.write_text(write_notes(args.repo, args.version, args.source, commit), encoding="utf-8")
        print(run("gh", "release", "create", tag, *map(str, files), "-R", args.home,
                  "--title", f"{args.title} {tag}", "--notes-file", str(notes_file)).strip())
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
    for name, function in (("publish", publish), ("tag", tag_here)):
        command = commands.add_parser(name)
        command.set_defaults(function=function)
        command.add_argument("--repo", required=True, help="the plugin's directory under plugins/")
        command.add_argument("--version", required=True)
        if name == "publish":
            command.add_argument("--title", required=True, help="the plugin's name")
            command.add_argument("--assets", type=Path, required=True, help="the folder with the release's files")
            command.add_argument("--home", required=True, help="the release home, <owner>/<repo>")
            command.add_argument("--source", required=True, help="this repository, <owner>/<repo>")
    args = parser.parse_args(argv)
    if not VERSION.fullmatch(args.version):
        sys.exit(f"::error::Not a version: {args.version}")
    return args.function(args)


if __name__ == "__main__":
    sys.exit(main())
