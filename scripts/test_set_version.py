"""Tests for set_version.py."""

import json
import tempfile
import unittest
from pathlib import Path

from set_version import main

MANIFEST = b'[package]\nname = "tilt"\nversion = "0.1.0"\n\n[dependencies]\nserde = { version = "1.0" }\n'


class SetVersion(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        for repo in ("open-a", "open-b"):
            (self.root / "plugins" / repo).mkdir(parents=True)
            self.manifest(repo).write_bytes(MANIFEST)

    def manifest(self, repo):
        return self.root / "plugins" / repo / "Cargo.toml"

    def stamp(self, *releases):
        return main(["--releases", json.dumps([{"repo": r, "version": v} for r, v in releases])], self.root)

    def test_every_released_plugin_gets_its_own_version(self):
        self.assertEqual(self.stamp(("open-a", "0.2.0"), ("open-b", "1.0.0")), 0)
        self.assertEqual(self.manifest("open-a").read_bytes(), MANIFEST.replace(b"0.1.0", b"0.2.0"))
        self.assertEqual(self.manifest("open-b").read_bytes(), MANIFEST.replace(b"0.1.0", b"1.0.0"))

    def test_a_crate_inside_the_plugin_gets_its_version(self):
        app = self.manifest("open-a").parent / "app/Cargo.toml"
        app.parent.mkdir()
        app.write_bytes(MANIFEST)
        self.stamp(("open-a", "0.2.0"))
        self.assertEqual(app.read_bytes(), MANIFEST.replace(b"0.1.0", b"0.2.0"))

    def test_a_failure_on_any_plugin_fails(self):
        for releases in ([("open-none", "0.2.0"), ("open-a", "0.2.0")], [("open-a", "0.2.0"), ("open-b", "0.2")]):
            with self.assertRaises((SystemExit, FileNotFoundError)):
                self.stamp(*releases)

    def test_the_line_endings_stay_as_they_are(self):
        windows = MANIFEST.replace(b"\n", b"\r\n")
        self.manifest("open-a").write_bytes(windows)
        main(["open-a", "0.2.0"], self.root)
        self.assertEqual(self.manifest("open-a").read_bytes(), windows.replace(b"0.1.0", b"0.2.0"))

    def test_a_version_with_a_carriage_return_is_refused(self):
        with self.assertRaises(SystemExit):
            main(["open-a", "0.2.0\r"], self.root)


if __name__ == "__main__":
    unittest.main()
