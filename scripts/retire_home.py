#!/usr/bin/env python3
"""Retires a plugin's release home once the plugin is released from here (ADR 0007, ADR 0013).

    scripts/retire_home.py open-gate open-de-esser   # check, and print what it would change
    scripts/retire_home.py open-gate --apply         # change it: the owner's decision, one at a time

A release home keeps its releases, tags, latest.json and gh-pages branch, and its Pages stays on or
off as it was: the hub serves the website once it's off (ADR 0016). What goes is the code in its
`main`, with the workflows that could still release it. Without --apply nothing is changed, and the
script exits with 1 if a release home isn't ready. With it, the same checks come first, and any
problem stops it before the first change.

Its last commit with code has to be the one that moved here. One commit after that is accepted if all it
does is remove `.github/dependabot.yml`, which was done in the release homes after the move and has
nothing to bring here. `history` then keeps that commit too.

The changes, in an order that leaves a working repository wherever it stops:
  1. the branch `history`, at the old `main`;
  2. the ruleset stops asking for the old builds, which can't run in a pull request that removes them;
  3. a pull request that leaves only the pointer README and COPYING in `main`, merged;
  4. the ruleset blocks every push to `main` and `history`;
  5. only collaborators can open a pull request.
Each one is skipped if it's already done, so run it again after a failure. At the end it checks that
the releases, tags and website are as they were. Run it in a checkout of an up-to-date `main`, with
gh signed in as an administrator of the release home and with the `workflow` scope. ADR 0007 says
how to undo it. Runs on Python 3.10.
"""

import argparse
import json
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request

from publish_release import newest, tag_commit
from publish_site import BRANCH as SITE_BRANCH
from publish_site import OWNER, ROOT, check_name
from release_plan import VERSION, run, title

SOURCE = f"{OWNER}/open-plugins"
SITES = f"https://{OWNER}.github.io"
HISTORY = "history"
RETIRE = "retire-release-home"
KEPT = ["COPYING", "README.md"]
DEPENDABOT = ".github/dependabot.yml"
SUBJECT = "Point to open-plugins, where the code is now"
BUILT_FROM = re.compile(rf"<!-- built-from: {re.escape(SOURCE)}@([0-9a-f]{{40}}) -->")
LOCKED_REFS = ["~DEFAULT_BRANCH", f"refs/heads/{HISTORY}"]
LOCKED_RULES = ["deletion", "non_fast_forward", "update"]


def api(path, method="GET", body=None, pages=False):
    """What GitHub's API answers, or None if a GET finds nothing there. Any other failure stops the script."""
    command = ["gh", "api", "--method", method, path]
    command += ["--paginate", "--slurp"] if pages else []
    command += ["--input", "-"] if body is not None else []
    result = subprocess.run(command, input=json.dumps(body) if body is not None else None, capture_output=True, encoding="utf-8")
    if result.returncode:
        if method == "GET" and "HTTP 404" in result.stderr:
            return None
        sys.exit(f"{method} {path} failed: {' '.join((result.stderr or result.stdout).split())}")
    answer = json.loads(result.stdout) if result.stdout.strip() else {}
    return [item for page in answer for item in page] if pages else answer


def fetch(url):
    """The text at a public address, or None if there's nothing there. Any other failure stops the script."""
    try:
        with urllib.request.urlopen(url, timeout=30) as response:
            return response.read().decode("utf-8", errors="replace")
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        sys.exit(f"{url} failed: {error}")
    except OSError as error:
        sys.exit(f"{url} failed: {error}")


def merge(home, number, head, method, email):
    """Merges the pull request with the owner's address, which the REST API can't set (AGENTS.md)."""
    run("gh", "pr", "merge", str(number), "-R", home, f"--{method}", "--match-head-commit", head, "--author-email", email)


def moved_from(repo):
    """The start of the release home commit that moved here, as move-plugin.sh wrote it, or None."""
    log = run("git", "log", "--format=%B", f"--grep=^Move {repo} in with its history")
    match = re.search(rf"^From https://github\.com/{OWNER}/{repo}, branch \S+, at ([0-9a-f]{{7,40}})\.", log, re.M)
    return match and match[1]


def readme(repo, name, site):
    lines = [
        f"# {name}",
        "",
        f"{name}'s source is now in [open-plugins](https://github.com/{SOURCE}/tree/main/plugins/{repo}), with the rest of the family. "
        "This repository keeps its releases.",
        "",
        f"- **Download:** [the latest release](https://github.com/{OWNER}/{repo}/releases/latest)",
        *([f"- **Website:** [{SITES.removeprefix('https://')}/{repo}]({SITES}/{repo}/)"] if site else []),
        f"- **Report a problem:** [open-plugins issues](https://github.com/{SOURCE}/issues)",
        f"- **The source before it moved:** [the `{HISTORY}` branch](https://github.com/{OWNER}/{repo}/tree/{HISTORY})",
        "",
        "Licensed under the [GPL-3.0-or-later](COPYING).",
    ]
    return "\n".join(lines) + "\n"


class Home:
    """What a release home looks like now."""

    def __init__(self, repo):
        self.repo, self.name, self.path = repo, f"{OWNER}/{repo}", f"repos/{OWNER}/{repo}"
        self.settings = api(self.path)
        if self.settings is None:
            return
        listed = lambda path: api(f"{self.path}/{path}{'&' if '?' in path else '?'}per_page=100", pages=True)
        self.branches = {b["name"]: b["commit"]["sha"] for b in listed("branches")}
        self.releases = listed("releases")
        self.tags = {t["name"]: t["commit"]["sha"] for t in listed("tags")}
        self.pulls = listed("pulls?state=all")
        self.pages = api(f"{self.path}/pages") if self.settings["has_pages"] else None
        self.rulesets = [api(f"{self.path}/rulesets/{r['id']}") for r in listed("rulesets?includes_parents=false")]
        self.main = self.branches.get("main")
        self.tree = {f["path"]: f["sha"] for f in api(f"{self.path}/git/trees/{self.main}")["tree"]} if self.main else {}
        self.has_site = (ROOT / "plugins" / repo / "site").is_dir()

    @property
    def pointer(self):
        """Whether `main` is the pointer README and COPYING already."""
        return sorted(self.tree) == KEPT

    @property
    def old_main(self):
        """The last commit with the code: `main` now, or `history` once the pull request is merged."""
        return self.branches.get(HISTORY) if self.pointer else self.main

    @property
    def ruleset(self):
        return self.rulesets[0]

    @property
    def rules(self):
        return sorted(r["type"] for r in self.ruleset["rules"])

    @property
    def locked(self):
        return (self.rules == LOCKED_RULES and sorted(self.ruleset["conditions"]["ref_name"]["include"]) == sorted(LOCKED_REFS)
                and self.ruleset["enforcement"] == "active")

    def kept(self):
        """What has to be the same afterwards."""
        # Not the releases' download counts, which change by themselves.
        return {
            "releases": [[r["tag_name"], r["draft"], r["prerelease"], r["body"], sorted((a["name"], a["id"]) for a in r["assets"])]
                        for r in self.releases],
            "tags": self.tags,
            f"{SITE_BRANCH} branch": self.branches.get(SITE_BRANCH),
            "Pages settings": self.pages and {k: self.pages.get(k) for k in ("build_type", "source", "cname", "html_url")},
        }


def check_release(home):
    """(problems, what's fine) for the newest release and the file installed plugins read."""
    published = {r["tag_name"][1:]: r for r in home.releases
                 if r["tag_name"].startswith("v") and VERSION.fullmatch(r["tag_name"][1:]) and not r["draft"] and not r["prerelease"]}
    version = newest(published)
    if version is None:
        return ["it has no release, so its plugin hasn't been released from here"], []
    first_line = (published[version]["body"] or "").splitlines()[:1]
    built = BUILT_FROM.fullmatch(first_line[0].strip()) if first_line else None
    if not built:
        return [f"its newest release, v{version}, wasn't made from {SOURCE}"], []
    wrong, fine = [], [f"v{version} was made from {SOURCE}@{built[1][:7]}"]
    tagged = tag_commit(f"{home.repo}/v{version}")
    if tagged != built[1]:
        wrong.append(f"the tag {home.repo}/v{version} here names {tagged or 'nothing'}, not {built[1]}")
    if drafts := [r["tag_name"] for r in home.releases if r["draft"]]:
        wrong.append(f"it has an unpublished draft: {', '.join(drafts)}")
    text = fetch(f"https://github.com/{home.name}/releases/latest/download/latest.json")
    try:
        latest = json.loads(text or "null") or {}
    except ValueError:
        latest = {}
    expected = f"https://github.com/{home.name}/releases/tag/v{version}"
    if (latest.get("version"), latest.get("url")) == (version, expected):
        fine.append(f"latest.json answers with {version}")
    else:
        wrong.append(f"latest.json doesn't answer with {version} and its page: {(text or 'nothing there')[:200]}")
    return wrong, fine


def check_site(home):
    """(problems, what's fine) for the website, and for pages that show a file `main` is about to lose."""
    wrong, fine, page = [], [], ""
    if home.has_site:
        page = fetch(f"{SITES}/{home.repo}/") or ""
        if page:
            fine.append(f"{SITES}/{home.repo}/ answers")
        else:
            wrong.append(f"{SITES}/{home.repo}/ doesn't answer")
    if home.pages and (home.pages["build_type"], home.pages["source"]["branch"]) != ("legacy", SITE_BRANCH):
        wrong.append(f"its Pages doesn't deploy from {SITE_BRANCH}, so removing its workflows would stop its website's updates (ADR 0007)")
    link = re.compile(rf"(?:github\.com/{home.name}/(?:blob|tree|raw)|raw\.githubusercontent\.com/{home.name})/(?:refs/heads/)?main/([^\"'\s<>?#)]+)")
    for where, text in ((f"{SITES}/{home.repo}/", page), (f"{SITES}/", fetch(f"{SITES}/") or "")):
        if lost := sorted(set(link.findall(text)) - set(KEPT)):
            wrong.append(f"{where} uses files that leave its main: {', '.join(lost)}")
    return wrong, fine


def unmoved(home, source):
    """What the last commit with code has that the one that moved here doesn't, or None if it's only Dependabot's removal."""
    since = api(f"{home.path}/compare/{source}...{home.old_main}")
    if since is None or since["status"] != "ahead":
        return f"which doesn't come after {source}"
    files = [(f["filename"], f["status"]) for f in since["files"]]
    if files != [(DEPENDABOT, "removed")]:
        shown = [f"{name} ({status})" for name, status in files if (name, status) != (DEPENDABOT, "removed")]
        more = f" and {len(shown) - 10} more" if len(shown) > 10 else ""
        return f"which changes {', '.join(shown[:10]) or 'no file'}{more}"
    # More commits can add up to the same files, with work in between that was undone: that's for the owner to look at.
    if since["ahead_by"] != 1:
        return f"{since['ahead_by']} commits later, where only one that removes {DEPENDABOT} is accepted"
    return None


def check_work(home):
    """(problems, what's fine) for work that is only in the release home."""
    wrong, fine = [], []
    source = moved_from(home.repo)
    if home.old_main is None:
        wrong.append(f"its main has no code and it has no {HISTORY} branch: find the old main first")
    elif source is None:
        wrong.append("no commit here says which commit of it moved in, so nothing shows that all its code is here")
    elif home.old_main.startswith(source):
        fine.append(f"all of its main, up to {source}, moved here")
    elif difference := unmoved(home, source):
        wrong.append(f"{source} moved here, but its last commit with code is {home.old_main[:7]}, {difference}: bring the difference here "
                     f"first, https://github.com/{home.name}/compare/{source}...{home.old_main[:7]}")
    else:
        fine.append(f"all of its main, up to {source}, moved here, and {home.old_main[:7]} after it only removes {DEPENDABOT}")
    if not home.pointer and home.branches.get(HISTORY, home.main) != home.main:
        wrong.append(f"its {HISTORY} branch is {home.branches[HISTORY][:7]}, not main's {home.main[:7]}")
    if waiting := [f"#{p['number']} {p['title']}" for p in home.pulls if p["state"] == "open" and p["head"]["ref"] != RETIRE]:
        wrong.append(f"it has open pull requests, to close or make here: {'; '.join(waiting)}")
    # A branch whose last commit was in a closed pull request was merged or turned down there. An open one is listed above.
    settled = {p["head"]["sha"] for p in home.pulls}
    loose = []
    for branch, commit in sorted(home.branches.items()):
        if home.old_main is None or branch in ("main", HISTORY, SITE_BRANCH, RETIRE) or commit in settled:
            continue
        if ahead := api(f"{home.path}/compare/{home.old_main}...{commit}")["ahead_by"]:
            loose.append(f"{branch} ({ahead} commit{'s' if ahead > 1 else ''})")
    if loose:
        wrong.append(f"it has branches with work that was never merged, to make here or delete: {', '.join(loose)}")
    if not waiting and not loose:
        fine.append("it has no open pull request and no unmerged branch")
    return wrong, fine


def check_settings(home):
    """(problems, what's fine) for what --apply relies on."""
    wrong = []
    if home.settings["default_branch"] != "main":
        wrong.append(f"its default branch is {home.settings['default_branch']}, not main")
    if not home.settings["permissions"]["admin"]:
        wrong.append("gh isn't signed in as an administrator of it")
    if not {"COPYING", "README.md"} <= set(home.tree):
        wrong.append("its main has no COPYING or no README.md")
    covers_main = [r for r in home.rulesets if r["target"] == "branch" and "~DEFAULT_BRANCH" in r["conditions"]["ref_name"]["include"]]
    if len(home.rulesets) != 1 or len(covers_main) != 1:
        wrong.append(f"it should have one ruleset, on its default branch, and has {len(home.rulesets)}: change this by hand")
    elif home.ruleset["bypass_actors"]:
        wrong.append("someone can bypass its ruleset: check why, and remove that by hand")
    # A release from its own workflow, or a deployment of its site.
    if busy := [r["name"] for r in api(f"{home.path}/actions/runs?per_page=50")["workflow_runs"] if r["status"] != "completed"]:
        wrong.append(f"it has workflows running: {', '.join(busy)}")
    return wrong, [] if wrong else ["its settings are as expected, and nothing is running"]


def check(home):
    """(problems, what's fine). It's ready when there are no problems."""
    if home.settings is None:
        return ["it doesn't exist"], []
    if home.settings["archived"]:
        return ["it's archived, so nothing in it can change"], []
    results = [step(home) for step in (check_release, check_site, check_work, check_settings)]
    return [w for wrong, _ in results for w in wrong], [f for _, fine in results for f in fine]


def files_removed(home):
    return sorted(p for p in home.tree if p not in KEPT)


def steps(home):
    """[(whether it's done, what it does, the function that does it)], in order."""
    # Once the ruleset is locked or main is the pointer, the old builds no longer matter.
    opened = home.locked or home.pointer or "required_status_checks" not in home.rules
    collaborators = home.settings["pull_request_creation_policy"] == "collaborators_only"
    old = home.old_main[:7]
    return [
        (HISTORY in home.branches, f"Create the branch {HISTORY} at {old}, the old main", keep_history),
        (opened, f"Ruleset \"{home.ruleset['name']}\": stop requiring the old builds. Pull requests are still required", drop_builds),
        (home.pointer, f"Pull request \"{SUBJECT}\", merged. main keeps COPYING, README.md becomes the text below, and these go: "
                       f"{', '.join(files_removed(home))}", replace_main),
        (home.locked, f"Ruleset \"{home.ruleset['name']}\": rules {', '.join(LOCKED_RULES)} on main and {HISTORY}, so nobody can push to them", lock),
        (collaborators, "Settings: only collaborators can open a pull request", collaborators_only),
    ]


def keep_history(home):
    api(f"{home.path}/git/refs", "POST", {"ref": f"refs/heads/{HISTORY}", "sha": home.main})


def put_ruleset(home, rules, include):
    old = home.ruleset
    api(f"{home.path}/rulesets/{old['id']}", "PUT", {
        "name": old["name"], "target": "branch", "enforcement": "active", "bypass_actors": [],
        "conditions": {"ref_name": {"include": include, "exclude": []}}, "rules": rules})


def drop_builds(home):
    rules = [r for r in home.ruleset["rules"] if r["type"] != "required_status_checks"]
    put_ruleset(home, rules, home.ruleset["conditions"]["ref_name"]["include"])


def lock(home):
    # The release job needs neither branch: it pushes a tag, and a site that isn't served by the hub goes to gh-pages.
    put_ruleset(home, [{"type": rule} for rule in LOCKED_RULES], LOCKED_REFS)


def collaborators_only(home):
    api(home.path, "PATCH", {"pull_request_creation_policy": "collaborators_only"})


def replace_main(home, sleep=time.sleep):
    if home.branches.get(HISTORY) != home.main:
        sys.exit(f"{HISTORY} isn't the main that would be replaced. Nothing was changed in main.")
    name, email = (run("git", "config", key).strip() for key in ("user.name", "user.email"))
    text = readme(home.repo, title(ROOT, home.repo), home.has_site)
    blob = api(f"{home.path}/git/blobs", "POST", {"content": text, "encoding": "utf-8"})["sha"]
    # With no base_tree, everything not listed goes.
    files = [{"path": p, "mode": "100644", "type": "blob", "sha": sha} for p, sha in (("COPYING", home.tree["COPYING"]), ("README.md", blob))]
    tree = api(f"{home.path}/git/trees", "POST", {"tree": files})["sha"]

    head = home.branches.get(RETIRE)
    if head:
        # Left by a run that stopped before the merge.
        commit = api(f"{home.path}/git/commits/{head}")
        if commit["tree"]["sha"] != tree or [p["sha"] for p in commit["parents"]] != [home.main]:
            sys.exit(f"Its branch {RETIRE} isn't what this run would push. Close its pull request, delete it, then run this again.")
    else:
        # Without an author GitHub would use the account's own address.
        who = {"name": name, "email": email}
        message = f"{SUBJECT}\n\nThe code moved to https://github.com/{SOURCE}, and the old main is the branch {HISTORY}."
        head = api(f"{home.path}/git/commits", "POST",
                   {"message": message, "tree": tree, "parents": [home.main], "author": who, "committer": who})["sha"]
        api(f"{home.path}/git/refs", "POST", {"ref": f"refs/heads/{RETIRE}", "sha": head})

    number = next((p["number"] for p in home.pulls if p["state"] == "open" and p["head"]["sha"] == head), None)
    if number is None:
        body = (f"The code is now in [open-plugins](https://github.com/{SOURCE}/tree/main/plugins/{home.repo}), which makes the releases. "
                f"The old `main` is the branch `{HISTORY}`. Releases, tags and the website stay as they are.\n\n"
                f"Made by `scripts/retire_home.py` ({SOURCE}, ADR 0007 and ADR 0013).")
        number = api(f"{home.path}/pulls", "POST", {"title": SUBJECT, "head": RETIRE, "base": "main", "body": body})["number"]
    for _ in range(20):
        pull = api(f"{home.path}/pulls/{number}")
        if pull["mergeable"] is not None:
            break
        sleep(3)  # GitHub works it out after the pull request opens.
    if not pull["mergeable"]:
        sys.exit(f"https://github.com/{home.name}/pull/{number} can't be merged. Look there, then run this again.")
    merge(home.name, number, head, "squash" if home.settings["allow_squash_merge"] else "merge", email)
    # Not needed any more: main has its files, and the pull request keeps its commit.
    api(f"{home.path}/git/refs/heads/{RETIRE}", "DELETE")


def report(home):
    """Prints the checks and the steps. Returns whether the release home is ready."""
    print(f"== {home.repo}")
    problems, fine = check(home)
    for line in fine:
        print(f"  ok       {line}")
    for line in problems:
        print(f"  PROBLEM  {line}")
    if problems:
        print("  Not ready. Nothing was changed.\n")
        return False
    todo = steps(home)
    for number, (done, what, _) in enumerate(todo, 1):
        print(f"  {number}. {'Already done: ' if done else ''}{what}")
    if not todo[2][0]:
        print("\n  The new README.md:\n")
        print("\n".join(f"    {line}".rstrip() for line in readme(home.repo, title(ROOT, home.repo), home.has_site).splitlines()))
    print()
    return True


def apply(home):
    """Makes the changes that are left, reading the release home again before each one."""
    before = home.kept()
    for index in range(len(steps(home))):
        done, what, change = steps(home)[index]
        if done:
            continue
        print(f"{index + 1}. {what}")
        change(home)
        home = Home(home.repo)
        if not steps(home)[index][0]:
            sys.exit(f"Step {index + 1} went through but doesn't show yet. Look at https://github.com/{home.name}, then run this again.")
    after = home.kept()
    changed = [what for what in before if before[what] != after[what]]
    changed += [w for step in (check_release, check_site) for w in step(home)[0]]
    if changed:
        print(f"::error::Not as before: {'; '.join(changed)}. If the plugin or its website was published meanwhile, that's expected: run this again. "
              "ADR 0007 says how to undo the retirement.")
        return 1
    print(f"Retired {home.name}. Its releases, tags, latest.json and website are as they were.")
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("repo", nargs="+", help="the plugin's repository name, such as open-gate")
    parser.add_argument("--apply", action="store_true", help="make the changes, for one release home that is ready")
    args = parser.parse_args(argv)
    if args.apply and len(args.repo) > 1:
        parser.error("--apply takes one release home at a time")
    homes = [Home(check_name(repo)) for repo in args.repo]
    ready = [home for home in homes if report(home)]
    if args.apply:
        return apply(ready[0]) if ready else 1
    print(f"Ready: {', '.join(h.repo for h in ready) or 'none'}. This was a dry run: nothing was changed.")
    return 0 if len(ready) == len(homes) else 1


if __name__ == "__main__":
    sys.exit(main())
