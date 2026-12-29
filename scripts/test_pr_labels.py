"""Tests for pr_labels.py: python3 -m unittest discover -s scripts"""

import unittest
from unittest.mock import patch

import pr_labels
from affected import packages_from_metadata
from pr_labels import MOST_NAMED, changes, labels_for
from test_affected import metadata

MANY = [f"open-p{n}" for n in range(MOST_NAMED + 1)]
PACKAGES = packages_from_metadata(metadata(
    ("xtask", "xtask", []),
    ("user_presets", "crates/presets", []),
    ("look", "crates/look", []),
    ("conformance", "crates/conformance", []),
    ("chorus", "plugins/open-chorus", ["user_presets", "conformance"]),
    ("loudness", "plugins/open-loudness-meter", ["user_presets"]),
    ("tuner", "plugins/open-guitar-tuner", []),
    ("tuner-mic", "plugins/open-guitar-tuner/tuner-mic", []),
    *((repo, f"plugins/{repo}", ["look"]) for repo in MANY),
))


class Labels(unittest.TestCase):
    def check(self, changed, *labels):
        self.assertEqual(labels_for(PACKAGES, changed, ignored={"chorus": {"conformance"}})[0], set(labels))

    def test_a_plugin_is_named_by_its_directory_not_its_crate(self):
        self.check(["plugins/open-loudness-meter/src/lib.rs"], "plugin:open-loudness-meter")
        self.check(["plugins/open-guitar-tuner/tuner-mic/src/main.rs"], "plugin:open-guitar-tuner")

    def test_a_shared_crate_names_the_plugins_that_use_it(self):
        self.check(["crates/presets/src/lib.rs"], "crate:presets", "plugin:open-chorus", "plugin:open-loudness-meter")

    def test_a_crate_only_the_tests_use_names_no_plugin(self):
        self.check(["crates/conformance/src/lib.rs"], "crate:conformance")

    def test_a_plugins_website_and_docs_name_it(self):
        self.check(["plugins/open-chorus/site/index.html"], "plugin:open-chorus", "area:website")
        self.check(["plugins/open-chorus/README.md"], "plugin:open-chorus", "area:docs")

    def test_too_many_plugins_get_one_label_beside_the_changed_ones(self):
        self.check(["crates/look/src/lib.rs"], "crate:look", "plugin:many")
        self.check(["crates/look/src/lib.rs", "plugins/open-chorus/src/lib.rs"], "crate:look", "plugin:many", "plugin:open-chorus")
        self.check([f"plugins/{repo}/src/lib.rs" for repo in MANY], "plugin:many")
        self.check(["Cargo.toml"], "plugin:many")

    def test_ci_and_root_docs_name_no_plugin(self):
        self.check([".github/workflows/build.yml", "scripts/affected.py"], "area:ci")
        self.check(["docs/roadmap.md", "AGENTS.md"], "area:docs")
        self.check([])

    def test_the_hub_and_the_bundle_have_an_area_and_no_plugin(self):
        self.check(["hub/index.html", "website/look.css"], "area:website")
        self.check(["bundle/plugins.json"], "area:packaging")


class Changes(unittest.TestCase):
    def test_labels_people_set_are_never_removed(self):
        current = {"release:minor", "build:all", "bug", "plugin:open-chorus", "area:docs"}
        self.assertEqual(changes({"plugin:open-fuzz", "area:docs"}, current), (["plugin:open-fuzz"], ["plugin:open-chorus"]))

    def calls(self, wanted, on_the_pull_request, in_the_repository):
        """The gh commands apply() runs, given the labels there already."""
        names = {"repos/o/r/issues/7/labels": on_the_pull_request, "repos/o/r/labels": in_the_repository}
        made = []
        with patch.object(pr_labels, "label_names", names.get), patch.object(pr_labels, "run", lambda *cmd: made.append(cmd)), \
                patch("builtins.print"):
            pr_labels.apply("o/r", 7, wanted)
        return made

    def test_only_a_missing_label_is_created(self):
        made = self.calls({"plugin:open-fuzz", "area:ci"}, set(), {"area:ci"})
        self.assertEqual([cmd[3] for cmd in made if cmd[:3] == ("gh", "label", "create")], ["plugin:open-fuzz"])
        self.assertEqual(made[-1], ("gh", "api", "repos/o/r/issues/7/labels", "-f", "labels[]=area:ci", "-f", "labels[]=plugin:open-fuzz"))

    def test_a_label_that_no_longer_fits_is_taken_off(self):
        self.assertEqual(self.calls(set(), {"area:ci", "release:patch"}, set()),
                         [("gh", "api", "-X", "DELETE", "repos/o/r/issues/7/labels/area%3Aci")])

    def test_nothing_is_sent_when_the_labels_are_right(self):
        self.assertEqual(self.calls({"area:ci"}, {"area:ci", "build:all"}, set()), [])


if __name__ == "__main__":
    unittest.main()
