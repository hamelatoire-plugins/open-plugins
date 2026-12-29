"""Tests for hub_site.py: python3 -m unittest discover -s scripts"""

import contextlib
import io
import json
import unittest
from pathlib import Path
from unittest import mock

import publish_site
from hub_site import SITES_FILE, build, check, main
from publish_site import HUB_SITES, ROOT, hub_changed
from test_publish_site import Temporary, write


class Hub(Temporary):
    def setUp(self):
        super().setUp()
        self.hub, self.out = self.tmp / "hub", self.tmp / "out"
        write(self.hub, {"index.html": "hub", "style.css": "css", ".github/workflows/pages.yml": "", ".git/HEAD": ""})
        write(self.tmp, {"plugins/open-chorus/site/index.html": "chorus", "plugins/open-chorus/docs/screenshots/plugin.png": "image",
                         "plugins/open-gate/site/index.html": "gate", "plugins/open-fuzz/README.md": ""})

    def build(self, *sites, served=None, own_pages=(), **options):
        return build(self.hub, self.out, sites, self.tmp, lambda path: served, lambda repo: repo in own_pages, **options)

    def files(self):
        return sorted(p.relative_to(self.out).as_posix() for p in self.out.rglob("*") if p.is_file())


class Build(Hub):
    def test_each_site_is_a_folder_beside_the_hubs_own_files(self):
        self.build("open-chorus", "open-gate")
        self.assertEqual(self.files(), [SITES_FILE, "index.html", "open-chorus/index.html", "open-chorus/screenshots/plugin.png",
                                        "open-gate/index.html", "style.css"])
        self.assertEqual((self.out / "index.html").read_text(), "hub")
        self.assertEqual(json.loads((self.out / SITES_FILE).read_text()), ["open-chorus", "open-gate"])

    def test_with_no_sites_the_hub_is_as_it_was(self):
        self.build()
        self.assertEqual(self.files(), [SITES_FILE, "index.html", "style.css"])

    def test_the_hubs_page_gets_the_shared_look_if_it_links_to_it(self):
        write(self.hub, {"index.html": '<link rel="stylesheet" href="look.css">'})
        self.build()
        self.assertIn("look.css", self.files())

    def test_a_look_of_the_hubs_own_stops_the_build(self):
        write(self.hub, {"index.html": '<link rel="stylesheet" href="look.css">', "look.css": ""})
        with self.assertRaisesRegex(SystemExit, "its own look.css"):
            self.build()

    def test_a_missing_page_stops_the_build(self):
        with self.assertRaisesRegex(SystemExit, "index.html"):
            self.build("open-fuzz")
        (self.hub / "index.html").unlink()
        with self.assertRaisesRegex(SystemExit, "index.html"):
            self.build()

    def test_a_plugin_that_is_not_here_stops_the_build(self):
        with self.assertRaisesRegex(SystemExit, "No plugin"):
            self.build("open-nothing")

    def test_a_site_never_replaces_the_hubs_own_files(self):
        write(self.hub, {"Open-Chorus/index.html": "mine"})
        with self.assertRaisesRegex(SystemExit, "its own open-chorus"):
            self.build("open-chorus")

    def test_a_symbolic_link_in_the_hub_is_refused(self):
        (self.hub / "link").symlink_to(self.tmp / "plugins")
        with self.assertRaisesRegex(SystemExit, "symbolic link"):
            self.build()

    def test_a_site_served_now_cannot_vanish_unless_its_own_pages_is_back_on(self):
        served = b'["open-chorus", "open-gate"]'
        with self.assertRaisesRegex(SystemExit, "serves open-chorus now"):
            self.build("open-gate", served=served)
        self.assertFalse(self.out.exists())
        self.build("open-gate", served=served, own_pages=["open-chorus"])

    def test_the_hubs_own_page_builds_from_this_repository(self):
        build(ROOT / "hub", self.out, (), ROOT, lambda path: None)
        self.assertEqual(self.files(), sorted([SITES_FILE, "index.html", "style.css", *(p.name for p in publish_site.WEBSITE.iterdir())]))

    def test_the_command_takes_the_page_from_here_with_or_without_the_old_argument(self):
        for args in (["build", "site"], ["build", "hub", "site"]):
            with mock.patch("hub_site.build", return_value=1) as built, contextlib.redirect_stdout(io.StringIO()):
                main(args)
            built.assert_called_once_with(ROOT / "hub", Path("site"))

    def test_a_website_over_the_limit_stops_the_build(self):
        with self.assertRaisesRegex(SystemExit, "over the 10 allowed"):
            self.build("open-chorus", limit=10)

    def test_the_sites_on_the_list_build(self):
        build(self.hub, self.out, HUB_SITES, ROOT, lambda path: None, releases=lambda repo: [])


class Check(Hub):
    def check(self, pages, own_pages=()):
        """`pages`: for each path, what it serves on each try. The last one repeats."""
        self.build("open-chorus", "open-gate")

        def served(path):
            page = pages[path].pop(0) if len(pages[path]) > 1 else pages[path][0]
            if isinstance(page, Exception):
                raise page
            return page

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = check(self.out, served, lambda repo: repo in own_pages, attempts=3, sleep=lambda _: None)
        return code, out.getvalue()

    def test_it_waits_out_an_old_page_and_a_network_error(self):
        code, _ = self.check({"": [b"old", b"hub"], "open-chorus/": [None, b"chorus"], "open-gate/": [OSError("reset"), b"gate"]})
        self.assertEqual(code, 0)

    def test_a_page_that_stays_wrong_fails_and_is_named(self):
        code, out = self.check({"": [b"hub"], "open-chorus/": [None], "open-gate/": [b"gate"]})
        self.assertEqual(code, 1)
        self.assertRegex(out, "::error::.*/open-chorus/ isn't")
        self.assertNotRegex(out, "::error::.*/open-gate/")

    def test_a_plugin_still_serving_its_own_copy_is_only_a_notice(self):
        code, out = self.check({"": [b"hub"], "open-chorus/": [b"older"], "open-gate/": [b"gate"]}, own_pages=["open-chorus"])
        self.assertEqual(code, 0)
        self.assertRegex(out, "::notice::.*/open-chorus/ is still served by")


class Start(unittest.TestCase):
    """When a merge here starts the hub's workflow."""

    def test_only_a_change_to_the_page_a_site_on_the_list_or_the_list_starts_it(self):
        with mock.patch.object(publish_site, "HUB_SITES", ("open-gate",)):
            self.assertTrue(hub_changed(["open-chorus", "open-gate"], []))
            self.assertTrue(hub_changed([], ["scripts/publish_site.py"]))
            self.assertTrue(hub_changed([], ["hub/index.html"]))
            self.assertFalse(hub_changed(["open-chorus"], ["plugins/open-chorus/site/index.html"]))

    def test_an_empty_list_never_starts_it(self):
        with mock.patch.object(publish_site, "HUB_SITES", ()):
            self.assertFalse(hub_changed(["open-gate"], ["scripts/publish_site.py"]))


if __name__ == "__main__":
    unittest.main()
