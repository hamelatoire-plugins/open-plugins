"""Tests for retire_home.py, against a GitHub kept in memory: python3 -m unittest discover -s scripts"""

import contextlib
import copy
import io
import json
import unittest
from unittest import mock

import retire_home
from retire_home import DEPENDABOT, HISTORY, KEPT, OWNER, RETIRE, SITES, SOURCE

REPO = "open-gate"
PATH = f"repos/{OWNER}/{REPO}"
CODE, BUILT = "c" * 40, "b" * 40
LATEST = f"https://github.com/{OWNER}/{REPO}/releases/latest/download/latest.json"
CHECKS = {"type": "required_status_checks", "parameters": {"required_status_checks": [{"context": "Build linux"}]}}


class Stopped(Exception):
    """The connection dropped just after a change."""


class GitHub:
    """One release home, as the API shows it. `stop_after` drops the connection after that many changes."""

    def __init__(self):
        self.settings = {"archived": False, "has_pages": True, "default_branch": "main", "permissions": {"admin": True},
                         "allow_squash_merge": True, "pull_request_creation_policy": "all"}
        self.trees = {"code": {"COPYING": "gpl", "README.md": "old", "src": "s", ".github": "w"}, "site": {"index.html": "i"}}
        self.commits = {CODE: ("code", []), "s" * 40: ("site", []), "0" * 40: ("code", [])}
        self.refs = {"main": CODE, "gh-pages": "s" * 40}
        self.releases = [self.release("0.7.1", f"<!-- built-from: {SOURCE}@{BUILT} -->\nNotes"), self.release("0.7.0", "Old")]
        self.tags = [{"name": "v0.7.1", "commit": {"sha": CODE}}]
        self.pulls, self.runs, self.ahead, self.blobs = [], [], {}, {}
        self.pages = {"build_type": "legacy", "source": {"branch": "gh-pages", "path": "/"}, "cname": None, "html_url": "x"}
        self.rulesets = [{"id": 1, "name": "Protect main", "target": "branch", "enforcement": "active", "bypass_actors": [],
                          "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
                          "rules": [{"type": "deletion"}, {"type": "non_fast_forward"}, {"type": "pull_request"}, CHECKS]}]
        self.web = {LATEST: json.dumps({"version": "0.7.1", "url": f"https://github.com/{OWNER}/{REPO}/releases/tag/v0.7.1"}),
                    f"{SITES}/{REPO}/": f'<a href="https://github.com/{OWNER}/{REPO}/blob/main/COPYING">', f"{SITES}/": "hub"}
        self.tagged, self.moved = BUILT, CODE[:7]
        self.changes, self.merged, self.stop_after = [], [], None
        self.since_move = None

    def commit_after_move(self, *files, commits=1, status="ahead"):
        """Makes `main` differ from the commit that moved here, by these (path, status) files."""
        self.moved = "0000000"
        self.since_move = {"status": status, "ahead_by": commits, "files": [{"filename": f, "status": s} for f, s in files]}
        return self

    @staticmethod
    def release(version, body):
        return {"tag_name": f"v{version}", "draft": False, "prerelease": False, "body": body, "assets": [{"name": "a.zip", "id": version}]}

    def rules(self):
        return [r["type"] for r in self.rulesets[0]["rules"]]

    def changed(self, what):
        self.changes.append(what)
        if len(self.changes) == self.stop_after:
            raise Stopped

    def api(self, path, method="GET", body=None, pages=False):
        if not path.startswith(PATH):
            return None
        path = path[len(PATH):].lstrip("/").split("?")[0]
        answer = self.read(path) if method == "GET" else self.write(method, path, body)
        if method != "GET":
            self.changed(f"{method} {path}")
        return copy.deepcopy(answer)

    def read(self, path):
        if path.startswith("git/trees/"):
            tree = self.trees[self.commits[path.split("/")[-1]][0]]
            return {"tree": [{"path": p, "sha": s} for p, s in tree.items()]}
        if path.startswith("git/commits/"):
            tree, parents = self.commits[path.split("/")[-1]]
            return {"tree": {"sha": tree}, "parents": [{"sha": p} for p in parents]}
        if path == f"compare/{self.moved}...{CODE}":
            return self.since_move
        if path.startswith("compare/"):
            return {"ahead_by": self.ahead.get(path.split("...")[1], 0)}
        if path.startswith("pulls/"):
            return {"mergeable": "required_status_checks" not in self.rules() and "update" not in self.rules()}
        return {"": self.settings, "branches": [{"name": n, "commit": {"sha": s}} for n, s in self.refs.items()], "releases": self.releases,
                "tags": self.tags, "pulls": self.pulls, "pages": self.pages, "rulesets": self.rulesets, "rulesets/1": self.rulesets[0],
                "actions/runs": {"workflow_runs": self.runs}}[path]

    def write(self, method, path, body):
        if method == "PATCH":
            self.settings.update(body)
        elif method == "DELETE":
            del self.refs[path.removeprefix("git/refs/heads/")]
        elif method == "PUT":
            self.rulesets[0].update(body)
        elif path == "git/refs":
            assert body["ref"].removeprefix("refs/heads/") not in self.refs, "a branch is never moved"
            self.refs[body["ref"].removeprefix("refs/heads/")] = body["sha"]
        elif path == "git/blobs":
            self.blobs["readme"] = body["content"]
            return {"sha": "readme"}
        elif path == "git/trees":
            self.trees["pointer"] = {f["path"]: f["sha"] for f in body["tree"]}
            return {"sha": "pointer"}
        elif path == "git/commits":
            assert body["author"]["email"] == body["committer"]["email"] == "owner@example.com"
            sha = "d" * 40
            self.commits[sha] = (body["tree"], body["parents"])
            return {"sha": sha}
        elif path == "pulls":
            self.pulls.append({"number": 9, "title": body["title"], "state": "open", "head": {"ref": body["head"], "sha": self.refs[body["head"]]}})
            return {"number": 9}
        else:
            raise AssertionError(f"unexpected {method} {path}")
        return {}

    def merge(self, home, number, head, method, email):
        pull = next(p for p in self.pulls if p["number"] == number)
        assert pull["head"]["sha"] == head
        self.commits["e" * 40] = (self.commits[head][0], [self.refs["main"]])
        self.refs["main"], pull["state"] = "e" * 40, "closed"
        self.merged.append((method, email))
        self.changed("merge")


class Retire(unittest.TestCase):
    def setUp(self):
        self.github = GitHub()
        config = {"user.name": "Owner\n", "user.email": "owner@example.com\n"}
        for name, value in {
            "api": lambda *args, **options: self.github.api(*args, **options),
            "fetch": lambda url: self.github.web.get(url),
            "merge": lambda *args: self.github.merge(*args),
            "moved_from": lambda repo: self.github.moved,
            "tag_commit": lambda tag: self.github.tagged,
            "run": lambda *command: config[command[-1]],
        }.items():
            patch = mock.patch.object(retire_home, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def run_it(self, *options):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = retire_home.main([REPO, *options])
        return code, out.getvalue()

    def refused(self, reason):
        """It isn't ready, for this reason, and --apply changes nothing either."""
        code, out = self.run_it("--apply")
        self.assertEqual(code, 1)
        self.assertIn(reason, out)
        self.assertEqual(self.github.changes, [])

    def check_retired(self):
        github = self.github
        self.assertEqual(github.refs[HISTORY], CODE)
        self.assertEqual(sorted(github.trees[github.commits[github.refs["main"]][0]]), KEPT)
        self.assertEqual(github.trees["pointer"]["COPYING"], "gpl")
        self.assertEqual(github.rules(), ["deletion", "non_fast_forward", "update"])
        self.assertEqual(github.rulesets[0]["conditions"]["ref_name"]["include"], ["~DEFAULT_BRANCH", "refs/heads/history"])
        self.assertEqual(github.settings["pull_request_creation_policy"], "collaborators_only")
        self.assertEqual(github.merged, [("squash", "owner@example.com")])


class DryRun(Retire):
    def test_without_the_flag_nothing_is_changed(self):
        code, out = self.run_it()
        self.assertEqual((code, self.github.changes), (0, []))
        self.assertIn("Create the branch history at ccccccc", out)
        self.assertIn("these go: .github, src", out)
        self.assertIn("# Open Gate", out)
        self.assertIn("Ready: open-gate", out)

    def test_the_flag_takes_one_release_home_at_a_time(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            retire_home.main([REPO, "open-limiter", "--apply"])

    def test_a_name_that_isnt_a_plugin_is_refused(self):
        with self.assertRaises(SystemExit):
            retire_home.main(["../open-gate"])


class Ready(Retire):
    def test_a_plugin_last_released_from_its_own_repository_isnt_ready(self):
        self.github.releases = self.github.releases[1:]
        self.refused("wasn't made from")

    def test_a_plugin_never_released_isnt_ready(self):
        self.github.releases = []
        self.refused("has no release")

    def test_the_release_needs_its_tag_here(self):
        self.github.tagged = None
        self.refused("the tag open-gate/v0.7.1 here names nothing")

    def test_a_draft_left_by_a_release_that_stopped_is_a_problem(self):
        self.github.releases.append({**GitHub.release("0.7.2", ""), "draft": True})
        self.refused("unpublished draft: v0.7.2")

    def test_latest_json_has_to_answer_with_the_newest_release(self):
        self.github.web[LATEST] = '{"version": "0.7.0"}'
        self.refused("latest.json doesn't answer with 0.7.1")
        del self.github.web[LATEST]
        self.refused("nothing there")
        self.github.web[LATEST] = "<html>"
        self.refused("latest.json doesn't answer")

    def test_the_website_has_to_answer_and_not_need_the_workflows(self):
        del self.github.web[f"{SITES}/{REPO}/"]
        self.refused("doesn't answer")
        self.github.web[f"{SITES}/{REPO}/"] = "site"
        self.github.pages["build_type"] = "workflow"
        self.refused("doesn't deploy from gh-pages")

    def test_a_website_served_by_the_hub_needs_no_pages(self):
        self.github.settings["has_pages"] = False
        self.assertEqual(self.run_it()[0], 0)

    def test_a_page_that_shows_a_file_of_the_old_main_is_a_problem(self):
        self.github.web[f"{SITES}/"] = f'<img src="https://raw.githubusercontent.com/{OWNER}/{REPO}/main/docs/plugin.png" alt="">'
        self.refused("uses files that leave its main: docs/plugin.png")

    def test_commits_made_there_after_the_move_are_a_problem(self):
        self.github.commit_after_move(("src/lib.rs", "modified"))
        self.refused("compare/0000000...ccccccc")
        self.github.moved = None
        self.refused("nothing shows that all its code is here")

    def test_a_commit_that_only_removes_dependabot_is_accepted(self):
        self.github.commit_after_move((DEPENDABOT, "removed"))
        code, out = self.run_it()
        self.assertEqual((code, self.github.changes), (0, []))
        self.assertIn(f"up to 0000000, moved here, and ccccccc after it only removes {DEPENDABOT}", out)
        self.assertIn("Create the branch history at ccccccc", out)

    def test_any_other_file_changed_after_the_move_is_a_problem(self):
        for status in ("modified", "added", "removed", "renamed"):
            for files in ([("src/lib.rs", status)], [(DEPENDABOT, "removed"), ("src/lib.rs", status)]):
                with self.subTest(files=files):
                    self.github.commit_after_move(*files)
                    self.refused(f"is ccccccc, which changes src/lib.rs ({status}): bring")

    def test_a_change_to_dependabots_file_that_isnt_its_removal_is_a_problem(self):
        for status in ("modified", "added", "renamed"):
            with self.subTest(status=status):
                self.github.commit_after_move((DEPENDABOT, status))
                self.refused(f"which changes {DEPENDABOT} ({status}): bring")

    def test_a_file_of_the_same_name_elsewhere_is_a_problem(self):
        self.github.commit_after_move(("docs/dependabot.yml", "removed"))
        self.refused("which changes docs/dependabot.yml (removed)")

    def test_more_than_the_one_commit_is_a_problem_even_if_the_files_add_up(self):
        self.github.commit_after_move((DEPENDABOT, "removed"), commits=3)
        self.refused("3 commits later")

    def test_a_main_that_doesnt_come_after_the_move_is_a_problem(self):
        for status in ("diverged", "behind"):
            with self.subTest(status=status):
                self.github.commit_after_move((DEPENDABOT, "removed"), status=status)
                self.refused("which doesn't come after 0000000")
        self.github.since_move = None  # GitHub doesn't know the commit.
        self.refused("which doesn't come after 0000000")

    def test_a_long_difference_is_cut_short(self):
        self.github.commit_after_move(*((f"src/{n:02}.rs", "added") for n in range(12)))
        self.refused("src/09.rs (added) and 2 more: bring")

    def test_an_open_pull_request_is_a_problem(self):
        self.github.pulls = [{"number": 4, "title": "Fix the hiss", "state": "open", "head": {"ref": "fix", "sha": "f" * 40}}]
        self.refused("#4 Fix the hiss")

    def test_a_branch_never_merged_is_a_problem_and_one_whose_pull_request_was_closed_isnt(self):
        self.github.refs["fix"] = "f" * 40
        self.github.ahead["f" * 40] = 2
        self.refused("fix (2 commits)")
        self.github.pulls = [{"number": 4, "title": "Fix the hiss", "state": "closed", "head": {"ref": "fix", "sha": "f" * 40}}]
        self.assertEqual(self.run_it()[0], 0)

    def test_another_commit_on_history_is_a_problem(self):
        self.github.refs[HISTORY] = "0" * 40
        self.refused("its history branch is 0000000")

    def test_settings_it_doesnt_know_are_left_to_the_owner(self):
        self.github.rulesets[0]["bypass_actors"] = [{"actor_id": 1}]
        self.refused("can bypass its ruleset")
        self.github.rulesets.append(self.github.rulesets[0])
        self.refused("should have one ruleset")

    def test_a_running_workflow_and_a_login_without_the_rights_are_problems(self):
        self.github.runs = [{"name": "Build", "status": "queued"}]
        self.github.settings["permissions"]["admin"] = False
        self.refused("workflows running: Build")
        self.refused("administrator")

    def test_an_archived_or_missing_repository_isnt_ready(self):
        self.github.settings["archived"] = True
        self.refused("archived")
        self.github.settings = None
        self.refused("doesn't exist")


class Apply(Retire):
    def test_it_retires_the_release_home_and_leaves_what_users_need(self):
        before = copy.deepcopy((self.github.releases, self.github.tags, self.github.refs["gh-pages"], self.github.pages))
        self.assertEqual(self.run_it("--apply")[0], 0)
        self.check_retired()
        self.assertNotIn(RETIRE, self.github.refs)
        self.assertEqual((self.github.releases, self.github.tags, self.github.refs["gh-pages"], self.github.pages), before)

    def test_a_second_run_changes_nothing(self):
        self.run_it("--apply")
        done = len(self.github.changes)
        code, out = self.run_it("--apply")
        self.assertEqual((code, len(self.github.changes)), (0, done))
        self.assertEqual(out.count("Already done"), 5)

    def test_stopping_after_any_change_leaves_main_whole_and_a_second_run_finishes(self):
        self.stop_after_each_change(GitHub)

    def test_a_main_one_commit_past_the_move_is_retired_the_same_way(self):
        self.stop_after_each_change(lambda: GitHub().commit_after_move((DEPENDABOT, "removed")))

    def stop_after_each_change(self, release_home):
        self.github = release_home()
        self.assertEqual(self.run_it("--apply")[0], 0)
        self.check_retired()
        total = len(self.github.changes)
        for stop in range(1, total + 1):
            with self.subTest(stopped_after=self.github.changes[stop - 1]):
                changes, self.github = self.github.changes, release_home()
                self.github.stop_after = stop
                with self.assertRaises(Stopped):
                    self.run_it("--apply")
                main = self.github.trees[self.github.commits[self.github.refs["main"]][0]]
                self.assertIn(sorted(main), (KEPT, sorted(GitHub().trees["code"])))
                self.assertEqual(self.github.refs[HISTORY], CODE)
                self.assertTrue({"pull_request", "update"} & set(self.github.rules()), "main can't be pushed to directly")
                self.assertEqual(self.run_it("--apply")[0], 0)
                self.check_retired()
                self.github.changes = changes

    def test_a_branch_of_the_same_name_with_something_else_is_never_merged(self):
        self.github.refs[RETIRE] = "0" * 40
        with self.assertRaises(SystemExit) as stopped:
            self.run_it("--apply")
        self.assertIn("isn't what this run would push", stopped.exception.code)
        self.assertEqual(self.github.refs["main"], CODE)

    def test_a_release_that_changed_meanwhile_is_reported(self):
        merge = self.github.merge
        self.github.merge = lambda *args: (merge(*args), self.github.releases.pop())
        code, out = self.run_it("--apply")
        self.assertEqual(code, 1)
        self.assertIn("Not as before: releases", out)


class Lookups(unittest.TestCase):
    """The commands themselves, with a stub for the programs they start."""

    def test_a_failed_lookup_is_never_an_empty_answer(self):
        answer = mock.Mock(returncode=1, stdout="", stderr="gh: Not Found (HTTP 404)")
        with mock.patch.object(retire_home.subprocess, "run", return_value=answer):
            self.assertIsNone(retire_home.api("repos/a/b"))
            with self.assertRaises(SystemExit):
                retire_home.api("repos/a/b", "PATCH", {})
            answer.stderr = "gh: Bad gateway (HTTP 502)"
            with self.assertRaises(SystemExit):
                retire_home.api("repos/a/b")

    def test_the_move_commit_says_what_moved(self):
        body = f"Move open-gate in with its history\n\nFrom https://github.com/{OWNER}/open-gate, branch main, at 2e2fa74.\nIts files move."
        with mock.patch.object(retire_home, "run", return_value=body):
            self.assertEqual(retire_home.moved_from("open-gate"), "2e2fa74")
            self.assertIsNone(retire_home.moved_from("open-limiter"))


if __name__ == "__main__":
    unittest.main()
