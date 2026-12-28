"""Tests for adr_lint.py: python3 -m unittest discover -s scripts"""

import unittest

from adr_lint import check

GOOD = "---\nstatus: accepted (built)\n---\n\n# A decision\n\nText.\n"


class AdrLint(unittest.TestCase):
    def one(self, text, expected):
        faults = check({"docs/adr/0001-first.md": text})
        self.assertEqual(len(faults), 1, faults)
        self.assertIn(expected, faults[0])

    def test_a_good_adr_passes_in_the_root_and_in_a_plugin(self):
        self.assertEqual(check({"docs/adr/0001-first.md": GOOD, "plugins/open-gate/docs/adr/0001-gate.md": GOOD}), [])

    def test_each_kind_of_status_passes(self):
        for status in ["proposed", "proposed (pull request #1)", "accepted", "superseded by ADR 0002",
                       "accepted (built); the framework is superseded by ADR 0002"]:
            with self.subTest(status=status):
                self.assertEqual(check({"docs/adr/0001-first.md": GOOD.replace("accepted (built)", status),
                                        "docs/adr/0002-second.md": GOOD}), [])

    def test_the_status_is_needed_in_the_front_matter(self):
        self.one("# A decision\n\nStatus: accepted\n", "0001-first.md:1: no front matter")
        self.one("---\ndate: 2026\n---\n\n# A decision\n", "no status")

    def test_an_unknown_status_is_a_fault(self):
        self.one(GOOD.replace("accepted", "agreed"), "0001-first.md:2: status 'agreed (built)'")
        self.one(GOOD.replace("accepted (built)", "superseded"), "doesn't start with")

    def test_a_status_names_an_adr_of_its_folder_or_the_root(self):
        superseded = GOOD.replace("accepted (built)", "superseded by ADR 0009")
        self.one(superseded, "names ADR 0009")
        self.assertEqual(check({"plugins/open-gate/docs/adr/0001-gate.md": superseded, "docs/adr/0009-root.md": GOOD}), [])

    def test_there_is_one_title_and_a_comment_in_code_is_not_one(self):
        self.one("---\nstatus: accepted\n---\n\nText.\n", "no title")
        self.one(GOOD + "\n# Another\n", "0001-first.md:9: a second title")
        self.assertEqual(check({"docs/adr/0001-first.md": GOOD + "\n```sh\n# a comment\n```\n"}), [])

    def test_a_badly_named_file_is_a_fault(self):
        for name in ["first.md", "1-first.md", "0001_first.md", "0001-First.md"]:
            with self.subTest(name=name):
                self.assertIn("file name", check({f"docs/adr/{name}": GOOD})[0])

    def test_a_number_is_used_once_in_a_folder_unless_it_is_known(self):
        files = {"docs/adr/0001-first.md": GOOD, "docs/adr/0001-other.md": GOOD}
        self.assertEqual(check(files), ["docs/adr/0001-other.md:1: ADR 0001 is also 0001-first.md"])
        self.assertEqual(check(files, {("docs/adr", "0001")}), [])

    def test_a_link_to_a_missing_adr_is_a_fault_in_any_markdown_file(self):
        self.assertEqual(check({
            "docs/adr/0001-first.md": GOOD,
            "plugins/open-gate/README.md": "[here](docs/adr/0003-gone.md) and [root](../../docs/adr/0001-first.md#why)\n",
            "plugins/open-gate/docs/adr/0002-gate.md": GOOD + "[it](0004-gone.md)\n",
        }), [
            "plugins/open-gate/README.md:1: links to plugins/open-gate/docs/adr/0003-gone.md, which doesn't exist",
            "plugins/open-gate/docs/adr/0002-gate.md:8: links to plugins/open-gate/docs/adr/0004-gone.md, which doesn't exist",
        ])

    def test_other_links_and_links_in_code_are_left_alone(self):
        text = ("[a](https://example.com/docs/adr/0009-x.md) [b](#docs) [c](gone.md) `[d](docs/adr/0009-x.md)`\n\n"
                "```\n[e](docs/adr/0009-x.md)\n```\n")
        self.assertEqual(check({"README.md": text}), [])


if __name__ == "__main__":
    unittest.main()
