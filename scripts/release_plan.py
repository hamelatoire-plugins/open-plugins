#!/usr/bin/env python3
"""Which plugins a push to main or a tag releases, and as which version (ADR 0008).

    scripts/release_plan.py --base <rev> --repository <owner>/<name>   # a merge: its pull request's labels
    scripts/release_plan.py --base <rev> --labels "release:minor"      # the same with labels given
    scripts/release_plan.py --tag open-tilt-eq/v0.2.0                  # a pushed tag
    scripts/release_plan.py --superseded <commit> --repository <owner>/<name>   # the runs a merge makes pointless

A merged pull request with release:patch, release:minor or release:major releases every plugin
whose own directory it changed, each bumped from its newest <repo>/vX.Y.Z tag. One with no tag
starts at 0.1.0, unless its release home already has a release: then its old tags were never pushed
here, and the plan stops rather than go back below what users have. With release:all-affected as
well, it also releases every other plugin the change affects (scripts/affected.py), such as the users of a changed shared crate, but not those that use it
only as a dev-dependency, in their tests, nor those never released: a first release makes a plugin's
identities permanent (ADR 0010), so only its own change or a pushed tag starts one. A plugin already tagged at
this commit keeps that version, so running the workflow again doesn't release it twice, and one
already released from a later commit is left out. A pushed tag releases that plugin at that
version. A push with no pull request releases nothing; a lookup that fails is an error. Prints the plan as JSON; with --github-output writes `releases` (the
JSON) and `any` to $GITHUB_OUTPUT.

--superseded prints the IDs of the unfinished runs of build.yml and bundle.yml that the merge
<commit> leaves pointless (ADR 0009), newest first. It is here because it must never name a run that
releases something. cancel-superseded.yml cancels them.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import quote

from affected import IGNORED, affected, dev_only, packages_from_metadata, versions_since

LEVELS = ["major", "minor", "patch"]
VERSION = re.compile(r"(\d+)\.(\d+)\.(\d+)")


def run(*cmd):
    """The command's output. Stops with its error message if it fails."""
    result = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8")
    if result.returncode:
        sys.exit(f"::error::{' '.join(cmd)[:120]} failed: {' '.join((result.stderr or result.stdout).split())}")
    return result.stdout


def gh_json(*args):
    """What `gh api` answers. Stops if it fails, so an error is never read as an empty answer."""
    return json.loads(run("gh", "api", *args))


def merged_labels(repository, commit):
    """The labels of the pull request `commit` came from. None if it came from no pull request."""
    pulls = gh_json(f"repos/{repository}/commits/{commit}/pulls")
    return {label["name"] for label in pulls[0]["labels"]} if pulls else None


def pointless_on_main(run, commit, older, labels, jobs):
    """Whether `run`, a push's run of build.yml, only tests a merge to main older than `commit`.

    `older(a, b)` says whether commit a comes before b, `labels(commit)` is merged_labels, and
    `jobs(run)` the names of the run's jobs that weren't skipped. A run whose merge has a release
    label stays, and so does one with a release job, whose label was taken off after it was read.
    """
    return (run["event"] == "push" and run["head_branch"] == "main" and run["status"] != "completed"
            and run["head_sha"] != commit and older(run["head_sha"], commit)
            and not any(label.startswith("release:") for label in labels(run["head_sha"]) or ())
            and not any(name.startswith("Release ") for name in jobs(run)))


def pointless_for_pull(run, pull):
    """Whether `run` is for `pull`, which has merged. A run made since is a later pull request's."""
    return (run["event"] == "pull_request" and run["status"] != "completed"
            and run["head_branch"] == pull["head"]["ref"]
            and (run["head_repository"] or {}).get("full_name") == (pull["head"]["repo"] or {}).get("full_name")
            and run["created_at"] <= pull["merged_at"])


def superseded(repository, commit):
    """The unfinished runs that the merge `commit` leaves pointless, newest first."""
    def runs(workflow, **query):
        fields = "&".join(f"{key}={quote(value, safe='')}" for key, value in query.items())
        return gh_json(f"repos/{repository}/actions/workflows/{workflow}/runs?per_page=100&{fields}")["workflow_runs"]

    def older(a, b):
        return subprocess.run(["git", "merge-base", "--is-ancestor", a, b], stderr=subprocess.DEVNULL).returncode == 0

    def jobs(run):
        answer = gh_json(f"repos/{repository}/actions/runs/{run['id']}/jobs?per_page=100")
        return [job["name"] for job in answer["jobs"] if job["conclusion"] != "skipped"]

    found = [run["id"] for run in runs("build.yml", event="push", branch="main")
             if pointless_on_main(run, commit, older, lambda sha: merged_labels(repository, sha), jobs)]
    for pull in gh_json(f"repos/{repository}/commits/{commit}/pulls"):
        if pull["merged_at"]:
            for workflow in ("build.yml", "bundle.yml"):
                found += [run["id"] for run in runs(workflow, event="pull_request", branch=pull["head"]["ref"])
                          if pointless_for_pull(run, pull)]
    return sorted(set(found), reverse=True)


def plugins_by_repo(packages):
    """{repository name: crate name} for every plugin. A crate inside a plugin's directory isn't one."""
    return {d.split("/", 1)[1]: name for name, (d, _) in packages.items() if d.startswith("plugins/") and d.count("/") == 1}


def versions_of(tags, repo):
    """The versions `repo` has a tag for, as tuples of numbers, oldest first."""
    return sorted(tuple(map(int, m.groups())) for t in tags
                  if t.startswith(repo + "/v") and (m := VERSION.fullmatch(t[len(repo) + 2:])))


def source_line(source, commit):
    """The line of the release notes that says which commit a release was built from."""
    return f"<!-- built-from: {source}@{commit} -->"


def built_from(release, source, commit):
    """Whether the notes of `release` say it was built from `commit` of `source`, and from nothing else."""
    lines = [line for line in (release.get("body") or "").splitlines() if line.startswith("<!-- built-from: ")]
    return lines == [source_line(source, commit)]


def releases_in(home):
    """Every release of the repository `home`, with its drafts if the token can see them.

    A repository with none answers with an empty list, so an error is always an error.
    """
    return [r for page in gh_json("--paginate", "--slurp", f"repos/{home}/releases?per_page=100") for r in page]


def untagged_release(home, source, commit):
    """The newest version published in `home` from anything but `commit`. None if there is none.

    A release built from `commit` is this one, published by an attempt that stopped before it tagged.
    A home that doesn't exist yet has no release: the release job stops there (ADR 0013).
    """
    exists = subprocess.run(["gh", "api", f"repos/{home}"], stdout=subprocess.PIPE, stderr=subprocess.PIPE, encoding="utf-8")
    if exists.returncode and "HTTP 404" in exists.stderr:
        return None
    versions = [tuple(map(int, m.groups())) for r in releases_in(home)
                if not r["draft"] and not built_from(r, source, commit) and (m := VERSION.fullmatch(r["tag_name"].removeprefix("v")))]
    return ".".join(map(str, max(versions))) if versions else None


def bump(tags, repo, level):
    """The next version of `repo` from its tags, bumped by `level`."""
    versions = versions_of(tags, repo)
    if not versions:
        return "0.1.0"
    major, minor, patch = versions[-1]
    return {"major": f"{major + 1}.0.0", "minor": f"{major}.{minor + 1}.0", "patch": f"{major}.{minor}.{patch + 1}"}[level]


def plan_for_merge(packages, changed, labels, tags, here=(), containing=(), versions=None, ignored=None, at_home=lambda repo: None):
    """The releases of a merge. `here` are the tags at its commit, `containing` those at it or later.

    `versions` and `ignored` are what affected() takes. The build passes the same `versions` and
    ignores nothing, so it builds all this releases. `at_home` gives the version a plugin with no tag
    has already released, or None.
    """
    level = next((lv for lv in LEVELS if f"release:{lv}" in labels), None)
    if level is None:
        return []
    repos = plugins_by_repo(packages)
    released = set()
    for path in changed:
        if any(p.search(path) for p in IGNORED):
            continue
        m = re.match(r"plugins/([^/]+)/", path)
        if m and m.group(1) in repos:
            released.add(m.group(1))
    if "release:all-affected" in labels:
        _, names = affected(packages, changed, versions, ignored)
        for repo in sorted(repo for repo, crate in repos.items() if crate in names and repo not in released):
            if versions_of(tags, repo) or at_home(repo):
                released.add(repo)
            else:
                print(f"{repo}: never released, so release:all-affected leaves it out", file=sys.stderr)
    plan, untagged = [], []
    for repo in sorted(released):
        if done := versions_of(here, repo):
            # Released from this commit already, by an earlier attempt or a pushed tag.
            version = ".".join(map(str, done[-1]))
            print(f"{repo}: this commit is already tagged v{version}", file=sys.stderr)
        elif versions_of(containing, repo):
            # A bump would publish this older code as the newest version.
            print(f"::warning::{repo}: already released from a later commit, which has this change, so not released again", file=sys.stderr)
            continue
        elif not versions_of(tags, repo) and (last := at_home(repo)):
            untagged.append(f"{repo} (v{last})")
            continue
        else:
            version = bump(tags, repo, level)
        plan.append(entry(repo, repos[repo], version))
    if untagged:
        sys.exit(f"::error::Already released, but with no <repo>/vX.Y.Z tag here to bump from: {', '.join(untagged)}. Nothing was released. "
                 "Push the tags the plugin moved in with (scripts/move-plugin.sh says how), then re-run all jobs.")
    return plan


def plan_for_tag(packages, tag):
    m = re.fullmatch(r"([^/]+)/v(\d+\.\d+\.\d+)", tag)
    if not m:
        sys.exit(f"Not a plugin release tag: {tag}")
    repos = plugins_by_repo(packages)
    if m.group(1) not in repos:
        sys.exit(f"No plugin in plugins/{m.group(1)}")
    return [entry(m.group(1), repos[m.group(1)], m.group(2))]


def entry(repo, crate, version):
    return {"repo": repo, "crate": crate, "version": version, "tag": f"{repo}/v{version}"}


def title(root, repo):
    """The plugin's name, from the first heading of its README."""
    readme = root / "plugins" / repo / "README.md"
    for line in readme.read_text(encoding="utf-8").splitlines() if readme.exists() else []:
        if line.startswith("# "):
            return line[2:].strip()
    return repo


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--base", help="the commit before the merge")
    group.add_argument("--tag", help="a pushed tag, <repo>/vX.Y.Z")
    group.add_argument("--superseded", metavar="COMMIT", help="a merge to main: print the runs it makes pointless")
    labels_from = parser.add_mutually_exclusive_group()
    labels_from.add_argument("--labels", default="", help="the merged pull request's labels, comma-separated")
    labels_from.add_argument("--repository", help="<owner>/<name>: look up the labels of the pull request HEAD came from, with gh")
    parser.add_argument("--github-output", action="store_true")
    args = parser.parse_args(argv)
    if args.superseded:
        if not args.repository:
            parser.error("--superseded needs --repository")
        for run_id in superseded(args.repository, args.superseded):
            print(run_id)
        return 0

    root = Path(run("git", "rev-parse", "--show-toplevel").strip())
    metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--no-deps"))
    packages = packages_from_metadata(metadata)
    if args.tag:
        plan = plan_for_tag(packages, args.tag)
    else:
        if args.repository:
            labels = merged_labels(args.repository, run("git", "rev-parse", "HEAD").strip())
            print("No pull request" if labels is None else f"Labels: {', '.join(sorted(labels)) or 'none'}", file=sys.stderr)
            labels = labels or set()
        else:
            labels = {label.strip() for label in args.labels.split(",") if label.strip()}
        changed = run("git", "diff", "--name-only", args.base, "HEAD").split()
        tags = lambda *which: run("git", "tag", "--list", *which).split()
        source = args.repository or "hamelatoire-plugins/open-plugins"
        head = run("git", "rev-parse", "HEAD").strip()
        plan = plan_for_merge(packages, changed, labels, tags(), tags("--points-at", "HEAD"), tags("--contains", "HEAD"),
                              versions_since(args.base), dev_only(metadata),
                              lambda repo: untagged_release(f"{source.split('/')[0]}/{repo}", source, head))
    for item in plan:
        item["title"] = title(root, item["repo"])

    print(json.dumps(plan, indent=2))
    if args.github_output:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write(f"releases={json.dumps(plan, separators=(',', ':'))}\n")
            out.write(f"any={'true' if plan else 'false'}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
