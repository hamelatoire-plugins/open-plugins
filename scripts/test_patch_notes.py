"""Tests for patch_notes.py: python3 -m unittest discover -s scripts"""

import re
import unittest

from patch_notes import body, inline, page, versions, wanted
from publish_site import ROOT

SITE = """<!doctype html>
<html lang="en">
<head>
  <title>Open Test: a plugin</title>
  <meta property="og:title" content="Open Test">
  <link rel="stylesheet" href="style.css">
</head>
<body>
  <header class="wrap top"><nav><a href="#download">Download</a> <a class="notes" href="patch-notes.html">Patch notes</a></nav></header>
  <main>Main page only</main>
  <footer>The footer</footer>
  <script src="download.js" defer></script>
</body>
</html>
"""
RELEASE = {"tag_name": "v0.1.0", "draft": False, "prerelease": False, "published_at": "2026-12-06T04:15:19Z",
           "html_url": "https://github.com/o/open-test/releases/tag/v0.1.0", "body": ""}
PULLS = "https://github.com/o/open-test/pull"


def release(tag, **values):
    return {**RELEASE, "tag_name": tag, **values}


def squash(text):
    return re.sub(r"\s*\n\s*", "", text).strip()


class Versions(unittest.TestCase):
    def names(self, home=(), here=()):
        return [version for version, _ in versions("open-test", home, here)]

    def test_the_newest_comes_first_by_number_not_by_text(self):
        self.assertEqual(self.names([release("v0.9.0"), release("v0.10.0"), release("v0.2.1")]), ["0.10.0", "0.9.0", "0.2.1"])

    def test_releases_here_and_in_the_release_home_are_one_list(self):
        here = [release("open-test/v0.3.0", body="here"), release("open-test/v0.2.0", body="here"), release("open-test-two/v9.0.0"), release("open-gate/v9.0.0")]
        found = versions("open-test", [release("v0.2.0"), release("v0.1.0")], here)
        self.assertEqual([(v, r["body"]) for v, r in found], [("0.3.0", "here"), ("0.2.0", "here"), ("0.1.0", "")])

    def test_drafts_withdrawn_releases_and_other_tags_are_left_out(self):
        home = [release("v0.4.0", draft=True), release("v0.3.0"), release("v0.2.0", prerelease=True), release("nightly"), release("v0.1.0")]
        self.assertEqual(self.names(home, [release("open-test/v0.3.0", prerelease=True)]), ["0.1.0"])


class Text(unittest.TestCase):
    def body(self, text):
        return squash(body(text, PULLS))

    def test_githubs_own_notes_become_a_list_with_short_links(self):
        text = ("## What's Changed\r\n* Add presets by @someone in https://github.com/o/open-test/pull/2\r\n\r\n"
                "## New Contributors\r\n* @someone made their first contribution in https://github.com/o/open-test/pull/2\r\n\r\n"
                "**Full Changelog**: https://github.com/o/open-test/compare/v0.1.0...v0.2.0")
        self.assertEqual(self.body(text), f'<ul><li>Add presets <a class="pull" href="{PULLS}/2">#2</a></li></ul>')

    def test_the_notes_written_here_link_to_the_right_repository(self):
        text = ("<!-- built-from: o/all@abc -->\nBuilt from [o/all@abc](https://github.com/o/all/tree/abc/plugins/open-test), where this plugin's source now lives.\n\n"
                "## Changes\n\n- Fix a click ([o/all#67](https://github.com/o/all/pull/67))\n- Fix a pop (#17)\n")
        self.assertEqual(self.body(text), '<ul><li>Fix a click <a class="pull" href="https://github.com/o/all/pull/67">#67</a></li>'
                                          f'<li>Fix a pop <a class="pull" href="{PULLS}/17">#17</a></li></ul>')

    def test_dependabots_lines_become_one(self):
        text = ("* Bump the actions group with 5 updates by @dependabot[bot] in https://github.com/o/open-test/pull/1\n"
                "- Bump the crates group with 1 update (#9)\n- Bump serde from 1.0.1 to 1.0.2 (#3)\n- Bump the output level (#4)\n")
        self.assertEqual(self.body(text), f'<ul><li>Bump the output level <a class="pull" href="{PULLS}/4">#4</a></li><li>Update dependencies</li></ul>')

    def test_a_summary_written_by_hand_is_shown(self):
        text = "The gate is **quieter**.\nMuch so.\n\nSecond paragraph.\n\n### Fixed\n- `Hold` in\n  long notes\n"
        self.assertEqual(self.body(text), "<p>The gate is <strong>quieter</strong>. Much so.</p><p>Second paragraph.</p>"
                                          "<h3>Fixed</h3><ul><li><code>Hold</code> in long notes</li></ul>")

    def test_text_that_says_nothing_gives_nothing(self):
        for text in (None, "", "**Full Changelog**: https://github.com/o/open-test/commits/v0.1.0", "## Changes\n"):
            with self.subTest(text):
                self.assertEqual(self.body(text), "")

    def test_nothing_in_a_release_can_add_markup(self):
        for text in ("<script>alert(1)</script>", "`<img src=x onerror=alert(1)>`", "**<b>**", '[<i>](https://a.example/"onclick="x)',
                     "[x](javascript:alert(1))", '# <script>', '- <script> by @a in https://github.com/o/r/pull/1', 'https://a.example/"><script>',
                     "<!-- <!-- --> --><script>", "<!-- never closed <script>"):
            with self.subTest(text):
                made = body(text, PULLS)
                self.assertEqual(re.findall(r"<(?!/?(?:p|ul|li|h3|code|strong|a)\b)", made), [])
                self.assertNotRegex(made, r'<a (?!(?:class="pull" )?href="https://[^"<>]*">)')

    def test_a_full_stop_after_an_address_is_not_part_of_it(self):
        self.assertEqual(inline("See https://a.example/b."), 'See <a href="https://a.example/b">https://a.example/b</a>.')


class Page(unittest.TestCase):
    def page(self, releases, site=SITE):
        return page(site, "open-test", releases, "o")

    def test_it_has_the_sites_header_footer_and_style_but_not_its_page_or_scripts(self):
        made = self.page([("0.1.0", RELEASE)])
        for text in ("<title>Open Test patch notes</title>", 'href="style.css"', 'href="./#download"', 'href="patch-notes.html" aria-current="page"',
                     "<footer>The footer</footer>", '<time datetime="2026-12-06">6 December 2026</time>'):
            self.assertIn(text, made)
        self.assertNotIn("Main page only", made)
        self.assertNotIn("<script", made)

    def test_a_release_with_no_notes_says_so_and_the_oldest_is_the_first(self):
        made = self.page([("0.2.0", release("v0.2.0")), ("0.1.0", RELEASE)])
        self.assertLess(made.index("No changes were listed"), made.index("The first release."))

    def test_a_plugin_with_no_release_has_a_page_that_says_so(self):
        self.assertIn("Open Test has no release yet.", self.page([]))

    def test_a_site_without_a_part_the_page_copies_is_an_error(self):
        with self.assertRaisesRegex(SystemExit, "no footer"):
            self.page([], SITE.replace("footer", "div"))

    def test_every_site_that_links_to_the_page_can_make_it(self):
        sites = [i for i in sorted(ROOT.glob("plugins/*/site/index.html")) if wanted(i.read_text(encoding="utf-8"))]
        self.assertTrue(sites)
        for index in sites:
            with self.subTest(index.parent.parent.name):
                self.page([("0.1.0", RELEASE)], index.read_text(encoding="utf-8"))
                # Their own style hides the header's links on a phone, all but the ones it names.
                self.assertIn(":not(.notes)", (index.parent / "style.css").read_text(encoding="utf-8"))
                self.assertIn('class="notes"', index.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
