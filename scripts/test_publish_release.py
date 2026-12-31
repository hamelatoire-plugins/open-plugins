"""Tests for publish_release.py and release_plan.py's lookups, on temporary git repositories with a stub gh."""

import contextlib
import io
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import publish_release
import release_plan
from publish_release import notes, problems, source_line

SOURCE = "owner/open-plugins"
COMMIT = "a" * 40
OTHER = "b" * 40

# Answers from $STUB/<name>.json, and records each release it creates as GitHub would list it.
GH = '''#!{python}
import json, os, pathlib, sys
stub, args = pathlib.Path(os.environ["STUB"]), sys.argv[1:]
if (stub / "down").exists():
    sys.exit("gh: Bad gateway (HTTP 502)")
if args[0] == "api" and args[-1].endswith("/pulls"):
    print((stub / "pulls.json").read_text())
elif args[0] == "api":
    home = args[-1].split("/")[2]
    if not (stub / (home + ".json")).exists():
        sys.exit("gh: Not Found (HTTP 404)")
    print("[" + (stub / (home + ".json")).read_text() + "]")
elif args[:2] == ["release", "create"]:
    path = stub / (args[args.index("-R") + 1].split("/")[1] + ".json")
    files = args[3:args.index("-R")]
    body = pathlib.Path(args[args.index("--notes-file") + 1]).read_text()
    assets = [dict(name=pathlib.Path(f).name, state="uploaded") for f in files]
    release = dict(tag_name=args[2], draft=False, prerelease=False, body=body, assets=assets, flags=args)
    path.write_text(json.dumps([release] + json.loads(path.read_text())))
else:
    sys.exit("unexpected: " + " ".join(args))
'''


def release(commit=COMMIT, names=("a.zip", "latest.json"), version="0.2.0", **fields):
    return {"tag_name": f"v{version}", "draft": False, "prerelease": False, "body": source_line(SOURCE, commit) + "\nNotes",
            "assets": [{"name": n, "state": "uploaded"} for n in names], **fields}


class Notes(unittest.TestCase):
    def test_a_pull_request_made_here_links_here_and_a_moved_commit_is_left_alone(self):
        text = notes("open-a", SOURCE, COMMIT, [("1", "Fix the tilt (#25)"), ("2", "Old fix (#8)"), ("3", "Close #4 at last")], {"1", "3"})
        self.assertIn(f"- Fix the tilt ([{SOURCE}#25](https://github.com/{SOURCE}/pull/25))\n", text)
        self.assertIn("- Old fix (#8)\n", text)
        self.assertIn("- Close #4 at last\n", text)


class Problems(unittest.TestCase):
    def check(self, published):
        return problems(published, SOURCE, COMMIT, ["a.zip", "latest.json"])

    def test_the_same_commit_with_every_asset_is_this_release(self):
        self.assertEqual(self.check(release()), [])
        self.assertEqual(self.check(release(body=release()["body"].replace("\n", "\r\n"))), [])

    def test_another_commit_or_no_commit_is_not(self):
        self.assertTrue(self.check(release(OTHER)))
        self.assertTrue(self.check(release(body=None)))
        self.assertTrue(self.check(release(body=f"Built from {COMMIT[:7]}")))

    def test_a_commit_subject_cannot_claim_a_commit(self):
        self.assertTrue(self.check(release(body=f"{source_line(SOURCE, OTHER)}\n- {source_line(SOURCE, COMMIT)}")))

    def test_a_missing_or_unfinished_asset_is_reported(self):
        self.assertEqual(self.check(release(names=["a.zip"])), ["it has no latest.json"])
        unfinished = release()
        unfinished["assets"][0]["state"] = "starter"
        self.assertEqual(self.check(unfinished), ["it has no a.zip"])


class Dry(unittest.TestCase):
    """The plan, publish and tag steps, against a bare origin and a stub gh."""

    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name).resolve()
        self.stub, self.work = self.tmp / "stub", self.tmp / "work"
        self.stub.mkdir()
        self.program("gh", GH.replace("{python}", sys.executable))
        env = {"PATH": f"{self.stub}{os.pathsep}{os.environ['PATH']}", "STUB": str(self.stub),
               "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
               **{f"GIT_{who}_{what}": value for who in ("AUTHOR", "COMMITTER") for what, value in (("NAME", "t"), ("EMAIL", "t@example.com"))}}
        patch = mock.patch.dict(os.environ, env)
        patch.start()
        self.addCleanup(patch.stop)
        self.addCleanup(os.chdir, os.getcwd())

        subprocess.run(["git", "init", "-q", "--bare", str(self.tmp / "origin.git")], check=True)
        subprocess.run(["git", "init", "-q", "-b", "main", str(self.work)], check=True)
        os.chdir(self.work)
        self.git("remote", "add", "origin", str(self.tmp / "origin.git"))
        packages = []
        for name in ("a", "b"):
            packages.append({"id": name, "name": name, "manifest_path": f"{self.work}/plugins/open-{name}/Cargo.toml", "dependencies": []})
            self.home(f"open-{name}", [release(OTHER, ["a.zip", "latest.json"], "0.1.0")])
            self.home("open-plugins", [])
            assets = self.tmp / "release" / f"open-{name}"
            assets.mkdir(parents=True)
            for asset in ("a.zip", "latest.json"):
                (assets / asset).write_text("asset")
        metadata = json.dumps({"workspace_root": str(self.work), "workspace_members": ["a", "b"], "packages": packages})
        (self.stub / "metadata.json").write_text(metadata)
        self.program("cargo", '#!/bin/sh\ncat "$STUB/metadata.json"\n')
        self.pulls("release:patch")
        self.commit("Start")
        for name in ("a", "b"):
            self.git("tag", f"open-{name}/v0.1.0")
        self.git("push", "-q", "origin", "main", "--tags")
        self.first = self.commit("Fix both (#25)")

    def program(self, name, text):
        (self.stub / name).write_text(text)
        (self.stub / name).chmod(0o755)

    def git(self, *args):
        return subprocess.run(["git", *args], check=True, capture_output=True, text=True).stdout.strip()

    def commit(self, subject):
        for name in ("a", "b"):
            path = self.work / "plugins" / f"open-{name}" / "lib.rs"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(subject)
        self.git("add", ".")
        self.git("commit", "-q", "-m", subject)
        return self.git("rev-parse", "HEAD")

    def home(self, repo, releases=None):
        path = self.stub / f"{repo}.json"
        if releases is not None:
            path.write_text(json.dumps(releases))
        return json.loads(path.read_text())

    def pulls(self, *labels):
        (self.stub / "pulls.json").write_text(json.dumps([{"labels": [{"name": n} for n in labels]}] if labels else []))

    def fetch(self):
        """Starts a run: a fresh checkout has origin's tags, and only those."""
        self.git("fetch", "-q", "--prune", "origin", "+refs/tags/*:refs/tags/*")

    def plan(self):
        self.fetch()
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            release_plan.main(["--base", "HEAD^", "--repository", SOURCE])
        return {r["repo"]: r["version"] for r in json.loads(out.getvalue())}

    def call(self, *args):
        with contextlib.redirect_stdout(io.StringIO()):
            return publish_release.main(list(args))

    def publish(self, repo, version):
        return self.call("publish", "--repo", repo, "--version", version, "--title", "Open A",
                         "--assets", str(self.tmp / "release" / repo), "--home", f"owner/{repo}", "--source", SOURCE)

    def here(self, repo, version, *options, where="both"):
        with mock.patch.dict(publish_release.RELEASED, {repo: where}):
            return self.call("here", "--repo", repo, "--version", version, "--title", "Open A",
                             "--assets", str(self.tmp / "release" / repo), "--source", SOURCE, *options)

    def tag(self, repo, version):
        return self.call("tag", "--repo", repo, "--version", version)

    def refused(self, function, *args):
        with self.assertRaises(SystemExit) as stopped:
            function(*args)
        self.assertIsInstance(stopped.exception.code, str)
        return stopped.exception.code

    def test_a_release_is_published_with_its_notes_and_then_tagged(self):
        self.assertEqual(self.plan(), {"open-a": "0.1.1", "open-b": "0.1.1"})
        self.assertEqual(self.publish("open-a", "0.1.1"), 0)
        self.assertEqual(self.tag("open-a", "0.1.1"), 0)
        new = self.home("open-a")[0]
        self.assertEqual(new["tag_name"], "v0.1.1")
        self.assertIn(f"/{SOURCE}/pull/25", new["body"])
        self.assertNotIn("- Start", new["body"])
        self.assertEqual(publish_release.tag_commit("open-a/v0.1.1"), self.first)

    def test_the_notes_name_a_merged_pull_request_once_and_keep_a_moved_plugins_history(self):
        # A pull request of two commits, merged with a merge commit.
        self.git("checkout", "-q", "-b", "fix")
        self.commit("Try one thing")
        self.commit("Try another")
        self.git("checkout", "-q", "main")
        self.git("merge", "-q", "--no-ff", "-m", "Fix the hiss (#26)", "fix")
        body = publish_release.write_notes("open-a", "0.1.1", SOURCE, COMMIT)
        self.assertIn(f"- Fix the hiss ([{SOURCE}#26]", body)
        self.assertIn(f"- Fix both ([{SOURCE}#25]", body)
        self.assertNotIn("- Try", body)
        # A plugin moved in, whose history starts outside this repository.
        self.git("checkout", "-q", "--orphan", "moved")
        self.git("rm", "-rfq", ".")
        path = self.work / "plugins" / "open-c" / "lib.rs"
        path.parent.mkdir(parents=True)
        path.write_text("c")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "Old fix (#8)")
        self.git("checkout", "-q", "main")
        self.git("merge", "-q", "--allow-unrelated-histories", "-m", "Move open-c in with its history (#27)", "moved")
        body = publish_release.write_notes("open-c", "0.1.0", SOURCE, COMMIT)
        self.assertIn("- Old fix (#8)\n", body)
        self.assertIn(f"- Move open-c in with its history ([{SOURCE}#27]", body)

    def test_a_merge_commit_named_after_its_branch_shows_the_pull_requests_title(self):
        self.git("checkout", "-q", "-b", "fix")
        self.commit("Try one thing")
        self.git("checkout", "-q", "main")
        self.git("merge", "-q", "--no-ff", "-m", "Merge pull request #26 from owner/fix", "-m", "Fix the hiss\n\nMore about it.", "fix")
        body = publish_release.write_notes("open-a", "0.1.1", SOURCE, COMMIT)
        self.assertIn(f"- Fix the hiss ([{SOURCE}#26](https://github.com/{SOURCE}/pull/26))\n", body)
        self.assertNotIn("Merge pull request", body)
        self.assertNotIn("More about it", body)

    def test_a_version_older_than_the_release_homes_newest_is_refused(self):
        self.home("open-a", [release(OTHER, version="0.9.0"), release(OTHER, version="0.10.0")])
        before = self.home("open-a")
        self.assertIn("v0.10.0", self.refused(self.publish, "open-a", "0.9.1"))
        self.assertEqual(self.home("open-a"), before)

    def test_a_plugin_whose_tags_were_never_pushed_here_cannot_go_back_to_the_first_version(self):
        self.git("push", "-q", "origin", ":refs/tags/open-a/v0.1.0")
        self.home("open-a", [release(OTHER, version="0.7.0")])
        self.assertIn("open-a (v0.7.0)", self.refused(self.plan))
        self.assertIn("v0.7.0", self.refused(self.publish, "open-a", "0.1.0"))
        self.assertEqual(len(self.home("open-a")), 1)

    def test_a_rerun_after_a_failed_tag_push_only_tags(self):
        self.publish("open-a", "0.1.1")
        before = self.home("open-a")
        self.assertEqual(self.publish("open-a", "0.1.1"), 0)
        self.assertEqual(self.home("open-a"), before)
        self.assertEqual(self.tag("open-a", "0.1.1"), 0)
        self.assertEqual(self.tag("open-a", "0.1.1"), 0)

    def test_rerunning_every_job_keeps_the_finished_plugins_version(self):
        self.publish("open-a", "0.1.1")
        self.tag("open-a", "0.1.1")
        self.assertEqual(self.plan(), {"open-a": "0.1.1", "open-b": "0.1.1"})
        self.assertEqual(self.publish("open-a", "0.1.1"), 0)
        self.assertEqual(len(self.home("open-a")), 2)
        self.assertEqual(self.publish("open-b", "0.1.1"), 0)

    def test_a_pushed_annotated_tag_on_the_same_commit_sets_the_version(self):
        self.git("tag", "-a", "-m", "x", "open-a/v0.5.0")
        self.git("push", "-q", "origin", "open-a/v0.5.0")
        self.assertEqual(self.plan()["open-a"], "0.5.0")
        self.assertEqual(self.publish("open-a", "0.5.0"), 0)
        self.assertEqual(self.tag("open-a", "0.5.0"), 0)

    def test_a_plugin_released_from_a_later_commit_is_left_out(self):
        self.commit("Later (#26)")
        self.git("push", "-q", "origin", "HEAD:refs/tags/open-a/v0.1.1")
        self.git("checkout", "-q", self.first)
        self.assertEqual(self.plan(), {"open-b": "0.1.1"})

    def test_a_release_from_another_commit_is_refused(self):
        self.publish("open-a", "0.1.1")
        before = self.home("open-a")
        self.commit("Another (#26)")
        self.assertIn("isn't this release", self.refused(self.publish, "open-a", "0.1.1"))
        self.assertEqual(self.home("open-a"), before)

    def test_a_tag_on_another_commit_is_refused_before_publishing(self):
        self.git("push", "-q", "origin", "HEAD^:refs/tags/open-a/v0.1.1")
        self.refused(self.publish, "open-a", "0.1.1")
        self.refused(self.tag, "open-a", "0.1.1")
        self.assertEqual(len(self.home("open-a")), 1)

    def test_an_unpublished_draft_is_refused(self):
        self.home("open-a", [release(self.first, version="0.1.1", draft=True)])
        self.assertIn("draft", self.refused(self.publish, "open-a", "0.1.1"))

    def test_a_kind_of_asset_the_last_release_had_is_still_required(self):
        self.home("open-a", [release(OTHER, ["open-a-0.1.0-setup.exe"], "0.1.0")])
        with self.assertRaises(SystemExit) as stopped:
            self.publish("open-a", "0.1.1")
        self.assertEqual(stopped.exception.code, 1)
        self.assertEqual(len(self.home("open-a")), 1)

    def test_no_earlier_release_is_not_a_failed_lookup(self):
        self.home("open-a", [])
        self.assertEqual(self.publish("open-a", "0.1.1"), 0)
        (self.stub / "open-b.json").unlink()
        self.assertIn("404", self.refused(self.publish, "open-b", "0.1.1"))

    def test_a_failed_lookup_stops_the_plan_and_the_release(self):
        (self.stub / "down").touch()
        self.assertIn("502", self.refused(self.plan))
        self.assertIn("502", self.refused(self.publish, "open-a", "0.1.1"))

    def test_a_plugin_released_before_but_with_no_tag_here_stops_the_plan(self):
        self.git("push", "-q", "origin", ":refs/tags/open-a/v0.1.0")
        self.home("open-a", [release(OTHER, version=v) for v in ("0.9.0", "0.10.0", "0.1.0")])
        self.assertIn("open-a (v0.10.0)", self.refused(self.plan))

    def test_a_first_release_that_stopped_before_its_tag_can_be_planned_again(self):
        self.git("push", "-q", "origin", ":refs/tags/open-a/v0.1.0")
        self.home("open-a", [])
        self.assertEqual(self.plan()["open-a"], "0.1.0")
        self.publish("open-a", "0.1.0")
        self.assertEqual(self.plan()["open-a"], "0.1.0")

    def test_a_plugin_with_no_release_home_yet_doesnt_stop_the_others(self):
        self.git("push", "-q", "origin", ":refs/tags/open-a/v0.1.0")
        (self.stub / "open-a.json").unlink()
        self.assertEqual(self.plan(), {"open-a": "0.1.0", "open-b": "0.1.1"})

    def test_a_release_home_that_cant_be_looked_up_stops_the_plan(self):
        (self.stub / "down").touch()
        self.assertIn("502", self.refused(release_plan.untagged_release, "owner/open-a", SOURCE, COMMIT))

    def test_a_plugin_in_both_places_is_published_here_on_its_tag_without_the_old_checks_file(self):
        self.assertEqual(self.here("open-a", "0.1.1", "--check"), 0)
        self.assertEqual(self.home("open-plugins"), [])
        self.publish("open-a", "0.1.1")
        self.tag("open-a", "0.1.1")
        self.assertEqual(self.here("open-a", "0.1.1"), 0)
        [new] = self.home("open-plugins")
        self.assertEqual(new["tag_name"], "open-a/v0.1.1")
        self.assertEqual([a["name"] for a in new["assets"]], ["a.zip"])
        self.assertEqual(new["body"], self.home("open-a")[0]["body"])
        # GitHub's "Latest" is one per repository, so no plugin takes it. gh makes a missing tag itself.
        self.assertIn("--latest=false", new["flags"])
        self.assertIn("--verify-tag", new["flags"])
        # Run again, each step changes nothing.
        before = self.home("open-a"), self.home("open-plugins")
        self.here("open-a", "0.1.1", "--check")
        self.publish("open-a", "0.1.1")
        self.tag("open-a", "0.1.1")
        self.here("open-a", "0.1.1")
        self.assertEqual((self.home("open-a"), self.home("open-plugins")), before)

    def test_a_plugin_released_here_only_never_touches_a_release_home(self):
        # A first release, of a plugin with no repository and no tag.
        self.git("push", "-q", "origin", ":refs/tags/open-a/v0.1.0")
        (self.stub / "open-a.json").unlink()
        self.assertEqual(self.plan()["open-a"], "0.1.0")
        with mock.patch.dict(publish_release.RELEASED, {"open-a": "here"}):
            self.assertIn("this repository only", self.refused(self.publish, "open-a", "0.1.0"))
        self.assertEqual(self.here("open-a", "0.1.0", "--check", where="here"), 0)
        self.tag("open-a", "0.1.0")
        for _ in range(2):
            self.assertEqual(self.here("open-a", "0.1.0", where="here"), 0)
        [new] = self.home("open-plugins")
        self.assertEqual(new["tag_name"], "open-a/v0.1.0")
        self.assertEqual([a["name"] for a in new["assets"]], ["a.zip"])
        self.assertFalse((self.stub / "open-a.json").exists())

    def test_an_archived_release_home_takes_no_release(self):
        before = self.home("open-a")
        with mock.patch.dict(publish_release.RELEASED, {"open-a": "archived"}):
            self.assertIn("this repository only", self.refused(self.publish, "open-a", "0.1.1"))
        self.tag("open-a", "0.1.1")
        self.assertEqual(self.here("open-a", "0.1.1", where="archived"), 0)
        self.assertEqual([r["tag_name"] for r in self.home("open-plugins")], ["open-a/v0.1.1"])
        self.assertEqual(self.home("open-a"), before)

    def test_the_check_says_whether_there_is_a_release_home_to_publish_in(self):
        for where, home in (("home", "true"), ("both", "true"), ("here", "false"), ("archived", "false")):
            output = self.tmp / where
            with mock.patch.dict(os.environ, {"GITHUB_OUTPUT": str(output)}):
                self.here("open-a", "0.1.1", "--check", "--github-output", where=where)
            self.assertEqual(output.read_text(), f"home={home}\n")

    def test_the_release_job_skips_the_release_home_only_when_told_there_is_none(self):
        workflow = (Path(publish_release.__file__).parent.parent / ".github/workflows/build.yml").read_text(encoding="utf-8")
        job = workflow[workflow.index("\n  release:\n"):workflow.index("\n  updates:\n")]
        steps = job.split("\n      - ")
        for needle in ("create-github-app-token", "publish_release.py publish"):
            [step] = [s for s in steps if needle in s]
            self.assertIn("if: steps.places.outputs.home != 'false'", step)
        [check] = [s for s in steps if "here --check" in s]
        self.assertTrue(check.startswith("id: places"))
        self.assertIn("--github-output", check)

    def test_a_plugin_at_home_is_not_published_here(self):
        self.tag("open-a", "0.1.1")
        self.assertEqual(self.here("open-a", "0.1.1", "--check", where="home"), 0)
        self.assertEqual(self.here("open-a", "0.1.1", where="home"), 0)
        self.assertEqual(self.home("open-plugins"), [])

    def test_nothing_is_published_here_before_the_tag(self):
        self.assertIn("no tag", self.refused(self.here, "open-a", "0.1.1"))
        self.assertEqual(self.home("open-plugins"), [])

    def test_the_check_refuses_what_could_not_be_published_here(self):
        def refused_with(*releases):
            self.home("open-plugins", list(releases))
            return self.refused(self.here, "open-a", "0.1.1", "--check")

        self.assertIn("draft", refused_with(release(self.first, tag_name="open-a/v0.1.1", draft=True)))
        self.assertIn("isn't this release", refused_with(release(OTHER, tag_name="open-a/v0.1.1")))
        self.assertIn("open-a/v0.10.0", refused_with(release(OTHER, tag_name="open-a/v0.9.0"), release(OTHER, tag_name="open-a/v0.10.0")))
        self.git("push", "-q", "origin", "HEAD^:refs/tags/open-a/v0.1.1")
        self.assertIn("already names", refused_with())

    def test_another_plugins_releases_here_do_not_count(self):
        others = [release(OTHER, tag_name="open-b/v9.0.0"), release(OTHER, tag_name="open-a-b/v9.0.0"), release(OTHER, tag_name="v9.0.0")]
        self.home("open-plugins", others)
        self.tag("open-a", "0.1.1")
        self.assertEqual(self.here("open-a", "0.1.1"), 0)
        self.assertEqual([r["tag_name"] for r in self.home("open-plugins")][0], "open-a/v0.1.1")

    def test_a_push_with_no_pull_request_or_no_release_label_releases_nothing(self):
        self.pulls()
        self.assertEqual(self.plan(), {})
        self.pulls("bug, not release:patch")
        self.assertEqual(self.plan(), {})


if __name__ == "__main__":
    unittest.main()
