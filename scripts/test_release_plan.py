"""Tests for release_plan.py: python3 -m unittest discover -s scripts"""

import unittest

from affected import packages_from_metadata
from release_plan import bump, plan_for_merge, plan_for_tag
from test_affected import BUNDLER, metadata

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

    def test_all_affected_with_a_workspace_change_releases_every_plugin(self):
        self.assertEqual(len(released(["Cargo.lock"], ["release:patch", "release:all-affected"])), 3)

    def test_all_affected_releases_only_the_plugins_whose_entries_changed(self):
        plan = plan_for_merge(PACKAGES, ["bundler.toml"], {"release:patch", "release:all-affected"}, TAGS,
                              versions=lambda _: (BUNDLER, BUNDLER.replace('"Chorus"', '"OpenChorus"')))
        self.assertEqual([e["repo"] for e in plan], ["open-chorus"])

    def test_a_plugins_documentation_or_site_alone_releases_nothing(self):
        self.assertEqual(released(["plugins/open-chorus/README.md", "plugins/open-chorus/site/index.html"], ["release:patch"]), [])

    def test_the_highest_level_wins_when_several_are_set(self):
        self.assertEqual(released(["plugins/open-chorus/src/lib.rs"], ["release:patch", "release:major"]), [("open-chorus", "2.0.0")])


class Tag(unittest.TestCase):
    def test_a_tag_releases_that_plugin_at_that_version(self):
        self.assertEqual(plan_for_tag(PACKAGES, "open-guitar-tuner/v0.3.0"),
                         [{"repo": "open-guitar-tuner", "crate": "tuner", "version": "0.3.0", "tag": "open-guitar-tuner/v0.3.0"}])

    def test_a_tag_for_no_plugin_is_refused(self):
        with self.assertRaises(SystemExit):
            plan_for_tag(PACKAGES, "open-nothing/v1.0.0")
        with self.assertRaises(SystemExit):
            plan_for_tag(PACKAGES, "open-chorus/1.0.0")


if __name__ == "__main__":
    unittest.main()
