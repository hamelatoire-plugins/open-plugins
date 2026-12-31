"""Tests for hub_cards.py: python3 -m unittest discover -s scripts"""

import json
import unittest

from hub_cards import PAGE, cards_for, open_issues, released_plugins, sync
from publish_site import ADDRESS

HOME = "https://github.com/hamelatoire-plugins/open-chorus"
FOLDER = "https://github.com/hamelatoire-plugins/open-plugins/tree/main/plugins/open-chorus"


def coming(source, title="Open Chorus"):
    return f"""<article class="plugin">
  <a class="thumb" href="{source}"><img src="x.png" alt=""></a>
  <h3>{title}</h3> <span class="badge">Coming soon</span>
  <p>A chorus. It isn't out yet.</p>
  <a class="button" href="{source}">Follow on GitHub</a>
</article>"""


def done(source):
    return f"""<article class="plugin">
  <a class="thumb" href="{ADDRESS}/open-chorus/"><img src="x.png" alt=""></a>
  <h3><a href="{ADDRESS}/open-chorus/">Open Chorus</a></h3>
  <p>A chorus.</p>
  <a class="button primary" href="{ADDRESS}/open-chorus/#download">Download</a>
  <a class="button" href="{source}">Source</a>
</article>"""


class Sync(unittest.TestCase):
    def sync(self, html, repo="open-chorus", ready=True):
        return sync(html, {repo: "0.1.0"}, lambda _: ready)

    def test_a_released_plugins_card_is_switched_wherever_its_code_is(self):
        for source in (HOME, FOLDER):
            with self.subTest(source=source):
                self.assertEqual(self.sync(coming(source)), (done(source), ["open-chorus"], [], {}))

    def test_a_switched_card_is_left_as_it_is(self):
        self.assertEqual(self.sync(done(HOME)), (done(HOME), [], [], {}))

    def test_a_card_waits_for_its_site(self):
        html, switched, _, left = self.sync(coming(HOME), ready=False)
        self.assertEqual((html, switched, list(left)), (coming(HOME), [], ["open-chorus"]))

    def test_an_unusual_card_and_a_second_card_are_left_alone(self):
        for html in (coming(HOME).replace('class="button"', 'class="other"'), coming(HOME) * 2):
            after, switched, _, left = self.sync(html)
            self.assertEqual((after, switched, list(left)), (html, [], ["open-chorus"]))

    def test_a_plugin_with_no_card_is_reported_even_if_anothers_name_ends_the_same(self):
        html = done(HOME).replace("open-chorus", "open-multiband-compressor")
        self.assertEqual(self.sync(html, "open-compressor"), (html, [], ["open-compressor"], {}))

    def test_every_card_on_the_page_is_found(self):
        self.assertEqual(len(cards_for(PAGE.read_text(encoding="utf-8"), "open-de-esser")), 1)


class Released(unittest.TestCase):
    def test_an_empty_or_missing_list_is_an_error(self):
        for body in (None, b"{}"):
            with self.assertRaisesRegex(SystemExit, "lists no plugin"):
                released_plugins(lambda path: body)

    def test_no_released_plugin_is_left_out(self):
        released = {"open-gate": "0.7.1", "open-lofi": "1.0.0"}
        self.assertEqual(released_plugins(lambda path: json.dumps(released).encode()), released)


class Issues(unittest.TestCase):
    def test_only_issues_that_are_not_open_yet_are_opened(self):
        calls = []

        def run(*args):
            calls.append(args)
            return json.dumps([{"title": "Add open-gate to the hub"}])

        new = open_issues(["open-chorus"], ["open-gate"], {"open-chorus": "0.1.0", "open-gate": "0.2.0"}, run)
        self.assertEqual(new, ["Show open-chorus as released on the hub"])
        self.assertEqual([c[1] for c in calls], ["list", "create"])

    def test_with_nothing_to_change_github_is_not_asked(self):
        self.assertEqual(open_issues([], [], {}, run=None), [])


if __name__ == "__main__":
    unittest.main()
