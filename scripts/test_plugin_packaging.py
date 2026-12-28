"""Tests for plugin_packaging.py, and every packaging.toml here (ADR 0015)."""

import unittest
from pathlib import Path

from package import ROOT
from plugin_packaging import SHAPES, environment, parse, read

GATE = '''# A comment.
title = "Open Gate"

au_type = "aufx"
au_subtype = "Gate"
au_identifier = "com.h.gate"
'''
AUV3 = '''auv3_subtype = "Gat3"
auv3_identifier = "com.h.gate-auv3"
auv3_file_access = "no"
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

    def test_an_auv3_needs_all_its_keys_an_audio_unit_and_its_own_subtype(self):
        self.assertEqual(parse(GATE + AUV3)["auv3_file_access"], "no")
        self.refuses(GATE + AUV3.replace('auv3_file_access = "no"\n', ""), "the AUv3 has no auv3_file_access")
        self.refuses('title = "Open Gate"\n' + AUV3, "the AUv3 needs an Audio Unit")
        self.refuses(GATE + AUV3.replace("Gat3", "Gate"), "auv3_subtype must differ")
        self.refuses(GATE + AUV3.replace('"no"', '"No"'), "auv3_file_access can't be")

    def test_only_a_macos_installer_can_leave_an_auv3_out(self):
        macos = 'macos_package = "com.h.open-gate"\n'
        self.assertEqual(parse(GATE + AUV3 + macos + 'macos_auv3 = "no"\n')["macos_auv3"], "no")
        self.refuses(GATE + macos + 'macos_auv3 = "no"\n', "macos_auv3 is for a plugin with both")
        self.refuses(GATE + AUV3 + 'macos_auv3 = "no"\n', "macos_auv3 is for a plugin with both")
        self.refuses(GATE + AUV3 + macos + 'macos_auv3 = "yes"\n', "macos_auv3 can't be")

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
        # Only build-auv3.sh runs just for plugins with an AUv3, so only it may count on an AUv3's
        # values. The others must read them as ${NAME:-}, which is empty for the other plugins.
        def given(keys):
            return environment({k: "x" for k in keys}, Path("x"), "x", "x", "x", "1.0.0").keys()

        everything = given(SHAPES)
        without_auv3 = given(k for k in SHAPES if not k.startswith("auv3_"))
        for path in [*ROOT.glob("packaging/*/build*.*")]:
            with self.subTest(path.relative_to(ROOT).as_posix()):
                text = path.read_text(encoding="utf-8")
                optional = set(re.findall(r"\$\{(PLUGIN_[A-Z0-9_]+):-\}", text))
                needed = set(re.findall(r"\$(?:env:|\{)?(PLUGIN_[A-Z0-9_]+)(?!:-|[A-Z0-9_])", text))
                self.assertTrue(needed)
                self.assertEqual(optional - everything, set())
                self.assertEqual(needed - (everything if path.name == "build-auv3.sh" else without_auv3), set())


if __name__ == "__main__":
    unittest.main()
