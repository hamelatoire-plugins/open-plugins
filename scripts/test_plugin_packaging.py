"""Tests for plugin_packaging.py, and every packaging.toml here (ADR 0015)."""

import unittest
from pathlib import Path

from package import ROOT
from plugin_packaging import environment, parse, read

GATE = '''# A comment.
title = "Open Gate"

au_type = "aufx"
au_subtype = "Gate"
au_identifier = "com.h.gate"
'''


class Parse(unittest.TestCase):
    def refuses(self, text, message):
        with self.assertRaisesRegex(ValueError, message):
            parse(text)

    def test_the_values_are_read_and_comments_skipped(self):
        self.assertEqual(parse(GATE), {"title": "Open Gate", "au_type": "aufx", "au_subtype": "Gate", "au_identifier": "com.h.gate"})

    def test_an_unknown_key_is_refused(self):
        self.refuses(GATE + 'au_subtyp = "Gate"\n', "unknown key au_subtyp")

    def test_a_key_given_twice_is_refused(self):
        self.refuses(GATE + 'au_subtype = "Gat3"\n', "au_subtype is there twice")

    def test_part_of_a_formats_keys_is_refused(self):
        self.refuses(GATE.replace('au_subtype = "Gate"\n', ""), "the Audio Unit has no au_subtype")
        self.refuses(GATE + 'linux_package = "open-gate"\n', "the Linux packages has no summary or description")

    def test_a_plugin_without_a_title_is_refused(self):
        self.refuses(GATE.replace("title", "# title"), "the plugin has no title")

    def test_a_value_of_the_wrong_shape_is_refused(self):
        for line in ('au_type = "effect"', 'au_subtype = "Gat"', 'windows_app_id = "{5C49D8A9}"', 'title = "It\'s"', 'title = "$(x)"'):
            with self.subTest(line):
                self.refuses("\n".join([line, *(x for x in GATE.splitlines() if x.split(" ")[0] != line.split(" ")[0])]), "can't be")

    def test_anything_but_flat_strings_is_refused(self):
        for line in ("[au]", "au_type = aufx", 'title = "a" # b', r'title = "a\"b"'):
            with self.subTest(line):
                self.refuses(line, "not a `key")


class Scripts(unittest.TestCase):
    def test_every_packaging_toml_here_is_valid(self):
        for path in ROOT.glob("plugins/*/packaging.toml"):
            with self.subTest(path.parent.name):
                read(path.parent)

    def test_the_shared_scripts_read_only_values_they_are_given(self):
        import re
        values = {k: "x" for k in ("title", "summary", "description", "au_type", "au_subtype", "au_identifier",
                                   "windows_app_id", "macos_package", "linux_package")}
        given = environment(values, Path("x"), "x", "x", "x", "1.0.0").keys()
        for path in [*ROOT.glob("packaging/*/build.*")]:
            with self.subTest(path.relative_to(ROOT).as_posix()):
                read_here = set(re.findall(r"\$(?:env:|\{)?(PLUGIN_[A-Z_]+)", path.read_text(encoding="utf-8")))
                self.assertTrue(read_here)
                self.assertEqual(read_here - given, set())


if __name__ == "__main__":
    unittest.main()
