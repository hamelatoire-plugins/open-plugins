"""Tests for bundle_release.py, with no network."""

import contextlib
import io
import re
import unittest

from affected import IGNORED, ROOT
from bundle_release import OLD_HOME, decide, newest_bundle

HERE = "hamelatoire-plugins/open-plugins"
MAIN = "refs/heads/main"


def release(tag, draft=False, prerelease=False):
    return {"tag_name": tag, "draft": draft, "prerelease": prerelease}


class NewestBundle(unittest.TestCase):
    def newest(self, here, old=()):
        return newest_bundle(HERE, {HERE: list(here), OLD_HOME: list(old)}.__getitem__)

    def test_until_the_first_release_here_it_is_the_old_repositorys(self):
        self.assertEqual(self.newest([release("open-de-esser/v0.8.0")], [release("v0.3.9"), release("v0.3.12")]),
                         (OLD_HOME, (0, 3, 12), "v0.3.12"))

    def test_then_it_is_the_one_here_whatever_the_plugins_released(self):
        here = [release("open-gate/v9.0.0"), release("open-plugins-bundle/v0.3.13"), release("open-plugins-bundle/v0.4.0", draft=True)]
        self.assertEqual(self.newest(here, [release("v0.3.12")]), (HERE, (0, 3, 13), "open-plugins-bundle/v0.3.13"))

    def test_a_withdrawn_one_keeps_its_number_but_isnt_compared_with(self):
        here = [release("open-plugins-bundle/v0.3.13"), release("open-plugins-bundle/v0.3.14", prerelease=True)]
        self.assertEqual(self.newest(here), (HERE, (0, 3, 14), "open-plugins-bundle/v0.3.13"))

    def test_none_at_all_stops(self):
        with self.assertRaises(SystemExit):
            self.newest([])


class Decide(unittest.TestCase):
    def decide(self, event, ref=MAIN, enabled=True, **facts):
        with contextlib.redirect_stderr(io.StringIO()):
            result = decide(event, ref, enabled, (0, 3, 12), **facts)
        return result["version"], result["release"], result["build"]

    def test_the_daily_run_releases_only_what_changed(self):
        self.assertEqual(self.decide("schedule", changed=True), ("0.3.13", True, True))
        self.assertEqual(self.decide("schedule"), ("0.3.13", False, False))

    def test_a_merge_releases_only_with_a_label(self):
        self.assertEqual(self.decide("push", labels={"release:minor"}), ("0.4.0", True, True))
        self.assertEqual(self.decide("push", labels={"bug"}, changed=True), ("0.3.13", False, False))

    def test_a_merge_run_again_doesnt_release_twice(self):
        self.assertEqual(self.decide("push", labels={"release:patch"}, tagged=True)[1:], (False, False))

    def test_a_pull_request_or_another_branch_only_builds(self):
        self.assertEqual(self.decide("pull_request", "refs/pull/1/merge", changed=True)[1:], (False, True))
        self.assertEqual(self.decide("workflow_dispatch", "refs/heads/try", changed=True)[1:], (False, True))

    def test_nothing_is_released_before_the_switch(self):
        self.assertEqual(self.decide("schedule", enabled=False, changed=True)[1:], (False, False))
        self.assertEqual(self.decide("push", enabled=False, labels={"release:major"})[1:], (False, False))
        self.assertEqual(self.decide("workflow_dispatch", enabled=False, changed=True)[1:], (False, True))


class Workflow(unittest.TestCase):
    def names(self, workflow):
        return set(re.findall(r"^    name: (.+)$", (ROOT / ".github/workflows" / workflow).read_text(encoding="utf-8"), re.M))

    def test_no_job_shares_a_name_with_build_yml(self):
        # The "Protect main" ruleset requires build.yml's jobs by name, and a job here would count.
        self.assertEqual(self.names("bundle.yml") & self.names("build.yml"), set())

    def test_a_bundle_change_builds_no_plugin(self):
        for path in ("bundle/plugins.json", ".github/workflows/bundle.yml", "scripts/bundle_release.py"):
            self.assertTrue(any(p.search(path) for p in IGNORED), path)


if __name__ == "__main__":
    unittest.main()
