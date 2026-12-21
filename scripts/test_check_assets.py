"""Tests for check_assets.py."""

import unittest

from check_assets import main


class CheckAssets(unittest.TestCase):
    def test_the_same_kinds_with_a_new_version_pass(self):
        self.assertEqual(main(["0.3.1", "0.4.0", "open-x-0.3.1-macos.pkg", "latest.json", "--",
                               "open-x-0.4.0-macos.pkg", "latest.json"]), 0)

    def test_a_missing_installer_fails(self):
        self.assertEqual(main(["0.3.1", "0.4.0", "open-x-0.3.1-windows-setup.exe", "open-x-plugins-linux.zip", "--",
                               "open-x-plugins-linux.zip"]), 1)

    def test_a_new_kind_is_allowed(self):
        self.assertEqual(main(["0.3.1", "0.4.0", "--", "latest.json"]), 0)


if __name__ == "__main__":
    unittest.main()
