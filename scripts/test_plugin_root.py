"""Tests for plugin_root.py."""

import tempfile
import unittest
from pathlib import Path

from plugin_root import describe, prepare


class Describe(unittest.TestCase):
    def test_what_a_plugin_has_is_in_its_packaging_toml(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp) / "plugins/open-guitar-tuner"
            folder.mkdir(parents=True)
            has = lambda: {k: v for k, v in describe("tuner", Path(tmp)).items() if v and k not in ("repo", "crate", "name", "packaging")}
            self.assertEqual(has(), {})
            (folder / "packaging.toml").write_text(
                'title = "T"\nau_type = "aufx"\nau_subtype = "Tunr"\nau_identifier = "com.h.t"\nmacos_package = "com.h.t"\n')
            self.assertEqual(has(), {"au": {"type": "aufx", "manufacturer": "Hmlt", "subtype": "Tunr"}, "macos_installer": True})


class Prepare(unittest.TestCase):
    def test_a_signed_aax_plugin_comes_along_when_there_is_one(self):
        with tempfile.TemporaryDirectory() as tmp:
            root, bundled = Path(tmp), Path(tmp) / "bundled"
            (root / "plugins/open-guitar-tuner").mkdir(parents=True)
            (bundled / "Tuner.vst3").mkdir(parents=True)
            (bundled / "Tuner.clap").write_text("clap")
            folder = prepare("tuner", bundled, root)
            self.assertEqual(sorted(p.name for p in (folder / "target/bundled").iterdir()), ["Tuner.clap", "Tuner.vst3"])
            (bundled / "Tuner.aaxplugin").mkdir()
            prepare("tuner", bundled, root)
            self.assertTrue((folder / "target/bundled/Tuner.aaxplugin").is_dir())


if __name__ == "__main__":
    unittest.main()
