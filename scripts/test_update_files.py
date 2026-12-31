"""Tests for update_files.py: python3 -m unittest discover -s scripts"""

import contextlib
import io
import json
import unittest

from publish_site import OWNER, ROOT
from test_publish_site import Temporary, write
from update_files import PUBLISHES, READS, RELEASED, build, by_version, check

HOME, HERE = "open-gate", "open-plugins"


def release(tag, repository=HOME, prerelease=False, draft=False, digest="sha256:abc", files=("open-gate-plugins-windows.zip", "latest.json")):
    address = f"https://github.com/{OWNER}/{repository}/releases/download/{tag}"
    return {"tag_name": tag, "prerelease": prerelease, "draft": draft, "published_at": "2027-01-20T10:00:00Z",
            "assets": [{"name": n, "state": "uploaded", "size": 5, "digest": digest, "browser_download_url": f"{address}/{n}"} for n in files]}


def here(version, **options):
    return release(f"open-gate/v{version}", HERE, **options)


class Build(Temporary):
    def setUp(self):
        super().setUp()
        self.out = self.tmp / "out"
        write(self.tmp, {"plugins/open-gate/Cargo.toml": "", "plugins/open-fuzz/Cargo.toml": ""})

    def build(self, home=(), at_hub=(), where=None, served=None, homes=(HOME,), allow=()):
        """Builds with Open Gate's releases in its release home and here. Open Fuzz has none."""
        releases = {f"{OWNER}/{HOME}": list(home), f"{OWNER}/{HERE}": list(at_hub)}
        self.asked = []

        def look(repository):
            self.asked.append(repository)
            return releases[repository]

        return build(self.out, self.tmp, {HOME: where} if where else {}, allow, lambda path: json.dumps(served).encode() if served else None,
                     lambda: set(homes), look)

    def latest(self):
        return json.loads((self.out / HOME / "latest.json").read_text())

    def test_a_file_says_what_the_newest_release_is_and_holds(self):
        self.build([release("v0.7.1")])
        self.assertEqual(self.latest(), {
            "version": "0.7.1", "tag": "v0.7.1", "url": f"https://github.com/{OWNER}/open-gate/releases/tag/v0.7.1", "published": "2027-01-20T10:00:00Z",
            "files": [{"name": "open-gate-plugins-windows.zip", "size": 5, "sha256": "abc",
                       "url": f"https://github.com/{OWNER}/open-gate/releases/download/v0.7.1/open-gate-plugins-windows.zip"}]})

    def test_only_released_plugins_have_a_file_and_the_list_has_them_all(self):
        self.assertEqual(self.build([release("v0.7.1")]), {HOME: "0.7.1"})
        self.assertEqual(sorted(p.relative_to(self.out).as_posix() for p in self.out.rglob("*.json")), ["open-gate/latest.json", "releases.json"])
        self.assertEqual(json.loads((self.out / "releases.json").read_text()), {HOME: "0.7.1"})

    def test_a_plugin_with_no_release_home_is_not_looked_up(self):
        self.build([release("v0.7.1")])
        self.assertEqual(sorted(self.asked), [f"{OWNER}/open-gate", f"{OWNER}/open-plugins"])

    def test_versions_are_compared_as_numbers_whatever_the_order(self):
        self.build([release("v0.9.0"), release("v0.10.0"), release("v0.2.0")])
        self.assertEqual(self.latest()["version"], "0.10.0")

    def test_drafts_and_pre_releases_are_left_out(self):
        self.build([release("v0.9.0", draft=True), release("v0.8.0", prerelease=True), release("v0.7.1")])
        self.assertEqual(self.latest()["version"], "0.7.1")

    def test_only_a_plugins_own_exact_tags_count(self):
        tags = ["open-gate/v0.1.0", "open-gate/v0.1.0-rc1", "open-gate/v1", "open-noise-gate/v9.0.0", "open-gate-two/v9.0.0", "x/open-gate/v9.0.0", "v9.0.0"]
        self.assertEqual(list(by_version([release(t) for t in tags], "open-gate/v")), ["0.1.0"])

    def test_at_home_a_release_here_is_not_used(self):
        self.build([release("v0.7.1")], [here("0.8.0")])
        self.assertEqual(self.latest()["tag"], "v0.7.1")

    def test_in_both_the_file_points_here_for_the_same_version(self):
        self.build([release("v0.8.0")], [here("0.8.0")], "both")
        self.assertEqual(self.latest()["url"], f"https://github.com/{OWNER}/open-plugins/releases/tag/open-gate/v0.8.0")

    def test_in_both_before_the_first_release_here_the_file_points_home(self):
        self.build([release("v0.7.1")], [], "both")
        self.assertEqual(self.latest()["tag"], "v0.7.1")

    def test_withdrawing_a_release_here_is_enough_in_both(self):
        self.build([release("v0.8.0"), release("v0.7.1")], [here("0.8.0", prerelease=True)], "both", served={HOME: "0.8.0"})
        self.assertEqual(self.latest()["tag"], "v0.7.1")

    def test_an_archived_release_homes_releases_still_count(self):
        self.build([release("v0.7.1")], [], "archived")
        self.assertEqual(self.latest()["tag"], "v0.7.1")

    def test_a_release_here_follows_an_archived_release_homes(self):
        self.build([release("v0.7.1")], [here("0.8.0")], "archived", served={HOME: "0.7.1"})
        self.assertEqual(self.latest()["tag"], "open-gate/v0.8.0")

    def test_here_needs_no_release_home(self):
        self.build(at_hub=[here("0.1.0")], where="here", homes=())
        self.assertEqual(self.latest()["tag"], "open-gate/v0.1.0")

    def test_a_version_goes_down_only_when_the_newer_release_is_withdrawn(self):
        with self.assertRaisesRegex(SystemExit, "down from v0.8.0 to v0.7.1"):
            self.build([release("v0.7.1")], served={HOME: "0.8.0"})
        self.assertFalse(self.out.exists())
        self.build([release("v0.8.0", prerelease=True), release("v0.7.1")], served={HOME: "0.8.0"})
        self.assertEqual(self.latest()["version"], "0.7.1")

    def test_a_plugin_never_loses_its_file_unless_allowed(self):
        gone = {HOME: "0.7.1", "open-fuzz": "0.1.0"}
        with self.assertRaisesRegex(SystemExit, "open-fuzz has a file now"):
            self.build([release("v0.7.1")], served=gone)
        self.assertFalse(self.out.exists())
        self.assertEqual(self.build([release("v0.7.1")], served=gone, allow=["open-fuzz"]), {HOME: "0.7.1"})

    def test_a_file_with_no_checksum_stops_the_build(self):
        with self.assertRaisesRegex(SystemExit, "no SHA-256"):
            self.build([release("v0.7.1", digest=None)])

    def test_a_release_with_no_files_stops_the_build(self):
        with self.assertRaisesRegex(SystemExit, "has no files"):
            self.build([release("v0.7.1", files=("latest.json",))])

    def test_no_release_at_all_stops_the_build(self):
        with self.assertRaisesRegex(SystemExit, "No plugin has a release"):
            self.build()

    def test_a_failed_lookup_stops_the_build(self):
        def fail(_):
            raise SystemExit("gh api failed")

        with self.assertRaisesRegex(SystemExit, "gh api failed"):
            build(self.out, self.tmp, {}, (), lambda path: None, lambda: {HOME}, lambda r: [] if r.endswith(HERE) else fail(r))
        self.assertFalse(self.out.exists())

    def test_an_unknown_name_stops_the_build(self):
        with self.assertRaisesRegex(SystemExit, "No plugin open-nothing"):
            self.build([release("v0.7.1")], allow=["open-nothing"])

    def test_the_list_names_plugins_that_are_here_and_known_places(self):
        for repo, where in RELEASED.items():
            self.assertTrue((ROOT / "plugins" / repo / "Cargo.toml").is_file(), repo)
            self.assertIn(where, READS)
            self.assertIn(where, PUBLISHES)


class Check(Temporary):
    def check(self, *pages):
        """`pages`: what the one file's address serves on each try. The last one repeats."""
        write(self.tmp, {"open-gate/latest.json": "new"})
        tries = list(pages)

        def served(path):
            self.assertEqual(path, "open-plugins/open-gate/latest.json")
            page = tries.pop(0) if len(tries) > 1 else tries[0]
            if isinstance(page, Exception):
                raise page
            return page

        with contextlib.redirect_stdout(io.StringIO()):
            return check(self.tmp, served, 3, lambda seconds: None)

    def test_it_waits_for_the_new_file(self):
        self.assertEqual(self.check(None, OSError("timed out"), b"new"), 0)

    def test_an_old_file_at_the_end_fails(self):
        self.assertEqual(self.check(b"old"), 1)


if __name__ == "__main__":
    unittest.main()
