"""Tests for lint.py: python3 -m unittest discover -s scripts"""

import unittest

from lint import linted

PACKAGES = {
    "xtask": ("xtask", []),
    "presets": ("crates/presets", []),
    "open_chorus": ("plugins/open-chorus", ["presets"]),
    "open_delay": ("plugins/open-delay", []),
}


class Linted(unittest.TestCase):
    def test_xtask_and_every_shared_crate_are_checked_without_being_listed(self):
        self.assertEqual(linted(PACKAGES, []), ["presets", "xtask"])

    def test_a_listed_plugin_is_checked_too(self):
        self.assertEqual(linted(PACKAGES, ["open-chorus"]), ["open_chorus", "presets", "xtask"])

    def test_a_listed_plugin_that_is_not_here_is_an_error(self):
        with self.assertRaises(SystemExit):
            linted(PACKAGES, ["open-chorus", "open-gone"])


if __name__ == "__main__":
    unittest.main()
