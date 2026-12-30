"""Tests for release_plan.py: python3 -m unittest discover -s scripts"""

import unittest

from affected import affected, dev_only, packages_from_metadata
from release_plan import bump, plan_for_merge, plan_for_tag, pointless_for_pull, pointless_on_main
from test_affected import BUNDLER, lock, metadata

PACKAGES = packages_from_metadata(metadata(
    ("xtask", "xtask", []),
    ("presets", "crates/presets", []),
    ("compressor", "plugins/open-compressor", ["presets"]),
    ("chorus", "plugins/open-chorus", ["presets"]),
    ("tuner", "plugins/open-guitar-tuner", []),
))
TAGS = ["open-chorus/v1.2.3", "open-chorus/v1.10.0", "open-chorus/v1.9.9", "open-compressor/v0.4.1", "v9.9.9"]


def released(changed, labels):
    return [(e["repo"], e["version"]) for e in plan_for_merge(PACKAGES, changed, set(labels), TAGS)]


class Bump(unittest.TestCase):
    def test_bumps_the_newest_version_by_number_not_by_text(self):
        self.assertEqual(bump(TAGS, "open-chorus", "patch"), "1.10.1")
        self.assertEqual(bump(TAGS, "open-chorus", "minor"), "1.11.0")
        self.assertEqual(bump(TAGS, "open-chorus", "major"), "2.0.0")

    def test_a_plugin_with_no_tag_starts_at_0_1_0(self):
        self.assertEqual(bump(TAGS, "open-guitar-tuner", "major"), "0.1.0")

    def test_another_plugins_tags_and_old_bare_tags_are_ignored(self):
        self.assertEqual(bump(["open-chorus-extra/v5.0.0", "v9.9.9"], "open-chorus", "patch"), "0.1.0")


class Merge(unittest.TestCase):
    def test_no_release_label_releases_nothing(self):
        self.assertEqual(released(["plugins/open-chorus/src/lib.rs"], []), [])

    def test_a_label_releases_the_plugins_whose_directories_changed(self):
        self.assertEqual(released(["plugins/open-chorus/src/lib.rs", "plugins/open-compressor/src/lib.rs"], ["release:minor"]),
                         [("open-chorus", "1.11.0"), ("open-compressor", "0.5.0")])

    def test_an_app_inside_a_plugin_is_released_with_it(self):
        packages = packages_from_metadata(metadata(
            ("tuner", "plugins/open-tuner", []), ("tuner-mic", "plugins/open-tuner/tuner-mic", ["tuner"])))
        for changed in (["plugins/open-tuner/tuner-mic/src/main.rs"], ["Cargo.toml"]):
            plan = plan_for_merge(packages, changed, {"release:patch", "release:all-affected"}, ["open-tuner/v0.5.0"])
            self.assertEqual([(e["repo"], e["crate"], e["version"]) for e in plan], [("open-tuner", "tuner", "0.5.1")])

    def test_a_shared_crate_change_alone_releases_nothing(self):
        self.assertEqual(released(["crates/presets/src/lib.rs"], ["release:patch"]), [])

    def test_all_affected_releases_the_users_of_a_changed_crate(self):
        self.assertEqual(released(["crates/presets/src/lib.rs"], ["release:patch", "release:all-affected"]),
                         [("open-chorus", "1.10.1"), ("open-compressor", "0.4.2")])

    def test_all_affected_with_a_workspace_change_releases_every_plugin_released_before(self):
        self.assertEqual(released(["Cargo.lock"], ["release:patch", "release:all-affected"]),
                         [("open-chorus", "1.10.1"), ("open-compressor", "0.4.2")])

    def test_all_affected_never_makes_a_first_release_but_a_plugins_own_change_does(self):
        labels = ["release:patch", "release:all-affected"]
        self.assertNotIn("open-guitar-tuner", dict(released(["Cargo.lock"], labels)))
        self.assertEqual(dict(released(["Cargo.lock", "plugins/open-guitar-tuner/src/lib.rs"], labels))["open-guitar-tuner"], "0.1.0")

    def test_all_affected_releases_only_the_plugins_whose_entries_changed(self):
        plan = plan_for_merge(PACKAGES, ["bundler.toml"], {"release:patch", "release:all-affected"}, TAGS,
                              versions=lambda _: (BUNDLER, BUNDLER.replace('"Chorus"', '"OpenChorus"')))
        self.assertEqual([e["repo"] for e in plan], ["open-chorus"])

    def test_a_plugins_documentation_or_site_alone_releases_nothing(self):
        self.assertEqual(released(["plugins/open-chorus/README.md", "plugins/open-chorus/site/index.html"], ["release:patch"]), [])

    def test_the_highest_level_wins_when_several_are_set(self):
        self.assertEqual(released(["plugins/open-chorus/src/lib.rs"], ["release:patch", "release:major"]), [("open-chorus", "2.0.0")])


class ReleasedButNotTagged(unittest.TestCase):
    """A plugin whose old tags were never pushed here has nothing to bump from."""

    def plan(self, at_home, tags=TAGS):
        changed = ["plugins/open-chorus/src/lib.rs", "plugins/open-guitar-tuner/src/lib.rs"]
        return [(e["repo"], e["version"]) for e in plan_for_merge(PACKAGES, changed, {"release:patch"}, tags, at_home=at_home.get)]

    def test_it_stops_the_plan_and_names_every_such_plugin(self):
        with self.assertRaises(SystemExit) as stopped:
            self.plan({"open-chorus": "0.7.0", "open-guitar-tuner": "0.5.0"}, tags=[])
        self.assertIn("open-chorus (v0.7.0), open-guitar-tuner (v0.5.0)", stopped.exception.code)

    def test_all_affected_stops_on_such_a_plugin_too(self):
        with self.assertRaises(SystemExit) as stopped:
            plan_for_merge(PACKAGES, ["Cargo.lock"], {"release:patch", "release:all-affected"}, TAGS, at_home={"open-guitar-tuner": "0.5.0"}.get)
        self.assertIn("open-guitar-tuner (v0.5.0)", stopped.exception.code)

    def test_a_plugin_never_released_still_starts_at_0_1_0(self):
        self.assertEqual(self.plan({}), [("open-chorus", "1.10.1"), ("open-guitar-tuner", "0.1.0")])

    def test_a_plugin_with_tags_is_bumped_without_looking_at_its_release_home(self):
        self.assertEqual(self.plan({"open-chorus": "1.10.0"})[0], ("open-chorus", "1.10.1"))


class DevDependencies(unittest.TestCase):
    """release:all-affected follows what ships. CI's build still follows dev-dependencies."""

    METADATA = metadata(
        ("conformance", "crates/conformance", []),
        ("filters", "crates/filters", []),
        # A shared crate that uses `filters` normally, and `conformance` only in its tests.
        ("dynamics", "crates/dynamics", ["filters"], ["conformance"]),
        ("tester", "plugins/open-tester", [], ["conformance", "filters"]),
        ("user", "plugins/open-user", ["filters"]),
        ("both", "plugins/open-both", ["filters"], ["filters"]),
        ("indirect", "plugins/open-indirect", ["dynamics"], ["filters"]),
    )
    # As Cargo writes it: nothing says which dependencies are only for tests.
    LOCK = {
        "both 0.1.0": ["filters"],
        "conformance 0.1.0": ["log"],
        "dynamics 0.1.0": ["conformance", "filters"],
        "filters 0.1.0": ["maths"],
        "indirect 0.1.0": ["dynamics", "filters"],
        "log 1.0.0": [],
        "maths 1.0.0": [],
        "tester 0.1.0": ["conformance", "filters"],
        "user 0.1.0": ["filters"],
    }

    # Every plugin has been released, or release:all-affected would leave it out.
    TAGS = [f"open-{name}/v0.1.0" for name in ("tester", "user", "both", "indirect")]

    def check(self, changed, released, built, after=None):
        """`changed` releases the plugins `released`, and affects the packages `built` in CI."""
        packages = packages_from_metadata(self.METADATA)
        versions = lambda _: [lock(entries, own=packages) for entries in (self.LOCK, after or self.LOCK)]
        plan = plan_for_merge(packages, changed, {"release:patch", "release:all-affected"}, self.TAGS, versions=versions,
                              ignored=dev_only(self.METADATA))
        self.assertEqual([e["crate"] for e in plan], released)
        self.assertEqual(affected(packages, changed, versions), (False, set(built)))

    def test_a_crate_used_only_in_tests_releases_nothing(self):
        self.check(["crates/conformance/src/lib.rs"], [], ["conformance", "dynamics", "tester", "indirect"])

    def test_a_crate_is_released_through_normal_dependencies_even_if_tests_use_it_too(self):
        self.check(["crates/filters/src/lib.rs"], ["both", "indirect", "user"],
                   ["filters", "dynamics", "both", "indirect", "tester", "user"])

    def test_a_build_dependency_counts_as_shipped(self):
        built = {"workspace_root": "/repo", "workspace_members": ["a"], "packages": [
            {"id": "a", "name": "a", "manifest_path": "/repo/plugins/open-a/Cargo.toml", "dependencies": [
                {"name": "codegen", "kind": "build"}, {"name": "codegen", "kind": "dev"}, {"name": "log", "kind": "dev"}]}]}
        self.assertEqual(dev_only(built), {"a": {"log"}})

    def test_a_lock_change_only_tests_see_releases_nothing(self):
        after = {k: v for k, v in self.LOCK.items() if k != "log 1.0.0"}
        self.check(["Cargo.lock", "crates/conformance/Cargo.toml"], [], ["conformance", "dynamics", "tester", "indirect"],
                   {**after, "log 1.0.1": []})

    def test_a_lock_change_that_ships_releases_its_users(self):
        after = {k: v for k, v in self.LOCK.items() if k != "maths 1.0.0"}
        self.check(["Cargo.lock"], ["both", "indirect", "user"],
                   ["filters", "dynamics", "both", "indirect", "tester", "user"], {**after, "maths 1.0.1": []})

    def test_a_plugins_own_change_is_released_whatever_it_uses(self):
        self.check(["plugins/open-tester/src/lib.rs"], ["tester"], ["tester"])


class Tag(unittest.TestCase):
    def test_a_tag_releases_that_plugin_at_that_version(self):
        self.assertEqual(plan_for_tag(PACKAGES, "open-guitar-tuner/v0.3.0"),
                         [{"repo": "open-guitar-tuner", "crate": "tuner", "version": "0.3.0", "tag": "open-guitar-tuner/v0.3.0"}])

    def test_a_tag_for_no_plugin_is_refused(self):
        with self.assertRaises(SystemExit):
            plan_for_tag(PACKAGES, "open-nothing/v1.0.0")
        with self.assertRaises(SystemExit):
            plan_for_tag(PACKAGES, "open-chorus/1.0.0")


class Superseded(unittest.TestCase):
    PULL = {"head": {"ref": "fix", "repo": {"full_name": "o/r"}}, "merged_at": "2026-12-30T03:00:00Z"}

    def on_main(self, labels=frozenset(), jobs=(), **changed):
        run = {"event": "push", "head_branch": "main", "status": "pending", "head_sha": "a", **changed}
        return pointless_on_main(run, "b", lambda x, y: x < y, lambda sha: labels, lambda run: jobs)

    def for_pull(self, pull=PULL, **changed):
        return pointless_for_pull({"event": "pull_request", "head_branch": "fix", "status": "in_progress",
                                   "head_repository": {"full_name": "o/r"}, "created_at": "2026-12-30T02:00:00Z", **changed}, pull)

    def test_an_older_merges_tests_are_pointless_waiting_or_running(self):
        self.assertTrue(self.on_main())
        self.assertTrue(self.on_main(status="in_progress", jobs=["Affected", "Build linux"]))
        self.assertTrue(self.on_main(labels=None))

    def test_a_run_that_releases_is_never_pointless(self):
        for label in ("release:patch", "release:minor", "release:major", "release:all-affected"):
            self.assertFalse(self.on_main(labels={label, "area:ci"}))
        self.assertFalse(self.on_main(jobs=["Affected", "Release open-chorus"]))
        self.assertFalse(self.on_main(head_branch="open-chorus/v1.0.0"))

    def test_nightly_and_manual_runs_stay(self):
        self.assertFalse(self.on_main(event="schedule"))
        self.assertFalse(self.on_main(event="workflow_dispatch"))

    def test_the_merges_own_run_newer_ones_and_finished_ones_stay(self):
        self.assertFalse(self.on_main(head_sha="b"))
        self.assertFalse(self.on_main(head_sha="c"))
        self.assertFalse(self.on_main(status="completed"))

    def test_a_merged_pull_requests_own_runs_are_pointless(self):
        self.assertTrue(self.for_pull())
        self.assertFalse(self.for_pull(status="completed"))
        self.assertFalse(self.for_pull(head_branch="other"))
        self.assertFalse(self.for_pull(event="push"))

    def test_a_forks_branch_or_a_later_pull_request_with_the_same_name_stays(self):
        self.assertFalse(self.for_pull(head_repository={"full_name": "fork/r"}))
        self.assertFalse(self.for_pull(created_at="2026-12-30T04:00:00Z"))


if __name__ == "__main__":
    unittest.main()
