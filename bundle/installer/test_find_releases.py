"""Tests for find_releases.py and find_new_plugins.py, with no network: python3 -m unittest discover -s installer"""

import contextlib
import io
import unittest

import find_new_plugins
import find_releases


def release(version="0.7.1", **fields):
    file = {"name": "a.zip", "url": "https://github.com/hamelatoire-plugins/open-a/releases/download/v0.7.1/a.zip", "size": 1, "sha256": "0" * 64}
    return {"version": version, "tag": f"v{version}", "files": [file], **fields}


def serving(pages):
    def fetch(path):
        if path not in pages:
            raise OSError(f"404 {path}")
        return pages[path]
    return fetch


class Find(unittest.TestCase):
    def find(self, repos, pages):
        with contextlib.redirect_stderr(io.StringIO()) as self.said:
            return find_releases.find(repos, serving(pages))

    def test_the_manifest_has_plain_versions_wherever_the_release_is(self):
        pages = {"releases.json": {"open-a": "0.7.1", "open-b": "0.8.0"}, "open-a/latest.json": release(),
                 "open-b/latest.json": release("0.8.0", tag="open-b/v0.8.0")}
        found = self.find(["open-b", "open-a"], pages)
        self.assertEqual(find_releases.manifest(found), {"open-b": "v0.8.0", "open-a": "v0.7.1"})

    def test_a_plugin_with_no_release_is_left_out_with_a_warning(self):
        found = self.find(["open-a", "open-b"], {"releases.json": {"open-a": "0.7.1"}, "open-a/latest.json": release()})
        self.assertEqual(list(found), ["open-a"])
        self.assertIn("open-b has no release yet", self.said.getvalue())

    def test_a_failed_lookup_stops_instead_of_dropping_the_plugin(self):
        with self.assertRaises(OSError):
            self.find(["open-a", "open-b"], {"releases.json": {"open-a": "0.7.1", "open-b": "0.8.0"}, "open-a/latest.json": release()})
        with self.assertRaises(OSError):
            self.find(["open-a"], {})

    def test_nothing_released_stops(self):
        for pages in ({"releases.json": {}}, {"releases.json": {"open-z": "1.0.0"}}):
            with self.assertRaises(ValueError):
                self.find(["open-a"], pages)

    def test_a_file_that_cant_be_used_stops(self):
        elsewhere = {**release()["files"][0], "url": "https://github.com/someone/else/a.zip"}
        unchecked = {**release()["files"][0], "sha256": ""}
        for bad in (release("0.7"), release(files=[]), release(files=[elsewhere]), release(files=[unchecked])):
            with self.assertRaises(ValueError):
                self.find(["open-a"], {"releases.json": {"open-a": "0.7.1"}, "open-a/latest.json": bad})


class NewPlugins(unittest.TestCase):
    def test_only_released_plugins_that_arent_listed_or_skipped_are_new(self):
        released = {"open-c": "0.1.0", "open-a": "0.7.1", "open-lofi": "0.4.0", "open-b": "0.2.0"}
        self.assertEqual(find_new_plugins.new_plugins(released, {"open-a"}, "| open-b | ids |"), [
            {"repo": "open-b", "tag": "v0.2.0", "in_registry": True},
            {"repo": "open-c", "tag": "v0.1.0", "in_registry": False},
        ])


if __name__ == "__main__":
    unittest.main()
