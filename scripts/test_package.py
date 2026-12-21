"""Tests for package.py, on a moved plugin's real crate and bundle names."""

import tempfile
import unittest
import zipfile
from pathlib import Path

from package import PLATFORMS, main


class Package(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.artifacts = self.tmp / "artifacts"
        for platform in PLATFORMS:
            bundled = self.artifacts / f"open-plugins-{platform}"
            (bundled / "ChordGenerator.vst3/Contents").mkdir(parents=True)
            (bundled / "ChordGenerator.clap").write_text("clap")
        (self.artifacts / "open-plugins-macos-universal/ChordGenerator.component/Contents").mkdir(parents=True)
        installers = self.artifacts / "open-installers-linux-deb/open-chord-generator"
        installers.mkdir(parents=True)
        (installers / "open-chord-generator-0.2.0-linux-amd64.deb").write_text("deb")

    def package(self):
        out = self.tmp / "release"
        self.assertEqual(main(["--artifacts", str(self.artifacts), "--out", str(out), "--plugins", "-p chord_generator"]), 0)
        return out / "open-chord-generator"

    def test_the_installers_go_next_to_the_zips(self):
        self.assertTrue((self.package() / "open-chord-generator-0.2.0-linux-amd64.deb").is_file())

    def test_the_macos_zip_holds_the_audio_unit(self):
        names = zipfile.ZipFile(self.package() / "open-chord-generator-plugins-macos-universal.zip").namelist()
        self.assertIn("ChordGenerator.component/", names)

    def test_the_other_zips_hold_only_the_vst3_and_the_clap(self):
        names = zipfile.ZipFile(self.package() / "open-chord-generator-plugins-linux.zip").namelist()
        self.assertEqual(sorted({n.split("/")[0] for n in names}), ["ChordGenerator.clap", "ChordGenerator.vst3"])


if __name__ == "__main__":
    unittest.main()
