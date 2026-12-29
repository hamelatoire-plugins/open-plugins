"""Tests for publish_site.py: python3 -m unittest discover -s scripts"""

import contextlib
import io
import re
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import publish_site
from publish_site import BRANCH, MANIFEST, ROOT, assemble, changed_repos, check_name, plan, push, stale, wait
from test_patch_notes import RELEASE, SITE


def git(folder, *args):
    identity = ["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false"]
    return subprocess.run(["git", "-C", str(folder), *identity, *args], check=True, capture_output=True, text=True).stdout


def write(folder, files):
    for path, text in files.items():
        (folder / path).parent.mkdir(parents=True, exist_ok=True)
        (folder / path).write_text(text, encoding="utf-8")


class Temporary(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)


class Plan(Temporary):
    def setUp(self):
        super().setUp()
        write(self.tmp, {"plugins/open-chorus/site/index.html": "", "plugins/open-octaver/site/index.html": "",
                         "plugins/open-fuzz/README.md": "", "secret/site/index.html": ""})

    def plan(self, repos, app="id"):
        return plan(repos, app, root=self.tmp, home=lambda repo: repo != "open-octaver")

    def test_a_change_to_a_site_or_its_screenshots_publishes_that_plugin_only(self):
        self.assertEqual(changed_repos(["plugins/open-b/site/a/b.css", "plugins/open-a/docs/screenshots/plugin.png", "plugins/open-c/src/lib.rs",
                                        "plugins/open-d/docs/adr/0001.md", "plugins/open-e/site.md", "docs/roadmap.md"]), ["open-a", "open-b"])

    def test_a_plugin_with_no_site_or_no_release_home_is_skipped_with_a_notice(self):
        sites, notices = self.plan(["open-chorus", "open-fuzz", "open-octaver"])
        self.assertEqual(sites, ["open-chorus"])
        self.assertRegex(notices[0], "open-fuzz has no site/")
        self.assertRegex(notices[1], "open-octaver has no release home")

    def test_without_the_app_nothing_is_published_and_the_notice_names_the_sites(self):
        for app in (None, ""):
            sites, notices = self.plan(["open-chorus"], app)
            self.assertEqual(sites, [])
            self.assertRegex(notices[0], "RELEASE_APP_CLIENT_ID.*open-chorus")

    def test_no_changed_site_gives_no_notice_about_the_app(self):
        self.assertEqual(self.plan([], None), ([], []))

    def test_only_a_plugin_under_plugins_is_accepted(self):
        self.assertEqual(check_name("open-chorus", self.tmp), "open-chorus")
        for name in ("", ".", "../secret", "open-nothing", "open-chorus/", "open-chorus\n", "open-chorus; true", "--help"):
            with self.subTest(name), self.assertRaises(SystemExit):
                check_name(name, self.tmp)


class Assemble(Temporary):
    def test_the_screenshots_are_served_under_screenshots(self):
        write(self.tmp, {"site/index.html": "", "site/css/a.css": "", "docs/screenshots/plugin.png": "", "docs/screenshots/notes.md": ""})
        self.assertEqual(sorted(assemble(self.tmp)), ["css/a.css", "index.html", "screenshots/plugin.png"])

    def test_only_a_site_that_links_to_its_patch_notes_gets_the_page(self):
        write(self.tmp, {"site/index.html": SITE})
        self.assertIn(b"The first release.", assemble(self.tmp, lambda repo: [("0.1.0", RELEASE)])["patch-notes.html"])
        write(self.tmp, {"site/index.html": SITE.replace("patch-notes.html", "#download")})
        self.assertEqual(list(assemble(self.tmp, self.fail)), ["index.html"])

    def test_a_patch_notes_page_written_by_hand_is_refused(self):
        write(self.tmp, {"site/index.html": SITE, "site/patch-notes.html": ""})
        with self.assertRaisesRegex(SystemExit, "writes itself"):
            assemble(self.tmp, lambda repo: [])

    def test_only_a_site_that_links_to_the_shared_look_gets_it(self):
        write(self.tmp, {"site/index.html": '<link rel="stylesheet" href="look.css">'})
        self.assertEqual(sorted(assemble(self.tmp)), ["index.html", "look.css", "ubuntu-font-licence.txt", "ubuntu-light.woff2"])
        write(self.tmp, {"site/look.css": ""})
        with self.assertRaisesRegex(SystemExit, "comes from website/"):
            assemble(self.tmp)

    def test_every_site_has_the_shared_look_and_its_windows_accent(self):
        blue = re.search(r"BLUE: Color32 = Color32::from_rgb\(([^)]*)\)", (ROOT / "crates/look/src/theme.rs").read_text(encoding="utf-8"))[1]
        for site in sorted(ROOT.glob("plugins/*/site")):
            code = "".join(p.read_text(encoding="utf-8") for p in sorted((site.parent / "src").rglob("*.rs")))
            accent = re.search(r"Theme::new\(Color32::from_rgb\(([^)]*)\)", code)
            color = "#" + "".join(f"{int(n):02x}" for n in (accent[1] if accent else blue).split(","))
            with self.subTest(site.parent.name):
                self.assertIn('href="look.css"', (site / "index.html").read_text(encoding="utf-8"))
                self.assertIn(f"--accent: {color};", (site / "style.css").read_text(encoding="utf-8"))

    def test_a_change_to_the_look_builds_the_hub(self):
        self.assertTrue(publish_site.hub_changed([], ["website/look.css"]))
        self.assertFalse(publish_site.hub_changed([], ["docs/roadmap.md"]))

    def test_a_symbolic_link_is_refused(self):
        write(self.tmp, {"site/index.html": "", "outside": "secret"})
        (self.tmp / "site/link").symlink_to(self.tmp / "outside")
        with self.assertRaisesRegex(SystemExit, "symbolic link"):
            assemble(self.tmp)

    def test_every_plugins_site_has_the_files_its_page_shows(self):
        for site in sorted(ROOT.glob("plugins/*/site")):
            files = assemble(site.parent, lambda repo: [])
            page = files["index.html"].decode("utf-8")
            local = {u.split("#")[0].split("?")[0] for u in re.findall(r'(?:src|href|content)="((?!https?:|mailto:|data:|#|\./")[^"\s]+\.\w+)"', page)}
            with self.subTest(site.parent.name):
                self.assertEqual({u for u in local if "/" in u or u.endswith((".css", ".js", ".html"))} - set(files), set())


class Stale(Temporary):
    def test_only_a_page_that_differs_from_the_one_served_is_stale(self):
        write(self.tmp, {f"plugins/{repo}/site/index.html": SITE for repo in ("open-chorus", "open-gate", "open-fuzz")})
        write(self.tmp, {"plugins/open-wah/site/index.html": "no link"})
        releases = lambda repo: [("0.1.0", RELEASE)]
        page = assemble(self.tmp / "plugins/open-chorus", releases)["patch-notes.html"]
        served = {"open-chorus/patch-notes.html": page, "open-gate/patch-notes.html": b"older", "open-fuzz/patch-notes.html": None}
        self.assertEqual(stale(self.tmp, releases, served.__getitem__), ["open-fuzz", "open-gate"])


class Releases(unittest.TestCase):
    def test_a_long_list_is_read_to_its_end_and_a_missing_repository_has_none(self):
        pages = {1: [{}] * 100, 2: [{}] * 3}
        with mock.patch.object(publish_site, "gh_api", lambda path: pages[int(path.rsplit("=", 1)[1])]):
            self.assertEqual(len(publish_site.releases_in("test/long")), 103)
        with mock.patch.object(publish_site, "gh_api", lambda path: None):
            self.assertEqual(publish_site.releases_in("test/missing"), [])


class Push(Temporary):
    def setUp(self):
        super().setUp()
        self.home, self.plugin = self.tmp / "home.git", self.tmp / "plugin"
        git(self.tmp, "init", "--quiet", "--bare", "-b", "main", str(self.home))
        self.seed("main", {"README.md": "the code", ".github/workflows/pages.yml": "old"})
        write(self.plugin, {"site/index.html": "one", "site/old/page.html": "old", "docs/screenshots/plugin.png": "image"})

    def seed(self, branch, files):
        """Commits files to a branch of the release home by hand, as a person would."""
        work = Path(tempfile.mkdtemp(dir=self.tmp))
        git(work, "init", "--quiet", "-b", branch)
        if git(self.home, "branch", "--list", branch):
            git(work, "pull", "--quiet", str(self.home), branch)
        write(work, files)
        git(work, "add", "-A")
        git(work, "commit", "--quiet", "-m", "By hand")
        git(work, "push", "--quiet", str(self.home), branch)

    def push(self):
        return push(assemble(self.plugin), str(self.home), "Publish")

    def files(self, branch=BRANCH):
        return git(self.home, "ls-tree", "-r", "--name-only", branch).split()

    def show(self, path):
        return git(self.home, "show", f"{BRANCH}:{path}")

    def test_the_first_push_creates_the_branch_and_leaves_main_alone(self):
        main = git(self.home, "rev-parse", "main")
        commit = self.push()
        self.assertEqual(git(self.home, "rev-parse", BRANCH).strip(), commit)
        self.assertEqual(self.files(), [".nojekyll", MANIFEST, "index.html", "old/page.html", "screenshots/plugin.png"])
        self.assertEqual(git(self.home, "rev-parse", "main"), main)
        self.assertEqual(git(self.home, "branch", "--format=%(refname:short)").split(), [BRANCH, "main"])

    def test_an_unchanged_site_pushes_nothing(self):
        commit = self.push()
        self.assertIsNone(self.push())
        self.assertEqual(git(self.home, "rev-parse", BRANCH).strip(), commit)

    def test_a_change_adds_a_commit_and_removes_only_files_it_published(self):
        first = self.push()
        self.seed(BRANCH, {"CNAME": "example.com", "old/kept.txt": "kept"})
        by_hand = git(self.home, "rev-parse", BRANCH).strip()
        (self.plugin / "site/old/page.html").unlink()
        write(self.plugin, {"site/index.html": "two"})
        commit = self.push()
        self.assertEqual(git(self.home, "rev-list", BRANCH).split(), [commit, by_hand, first])
        self.assertEqual(self.files(), [".nojekyll", MANIFEST, "CNAME", "index.html", "old/kept.txt", "screenshots/plugin.png"])
        self.assertEqual((self.show("index.html"), self.show("CNAME"), self.show("old/kept.txt")), ("two", "example.com", "kept"))

    def test_a_branch_made_by_hand_keeps_its_files(self):
        self.seed(BRANCH, {"notes.txt": "mine"})
        self.push()
        self.assertIn("notes.txt", self.files())

    def test_a_clash_with_a_file_it_did_not_publish_is_refused(self):
        self.seed(BRANCH, {"index.html": "mine"})
        with self.assertRaisesRegex(SystemExit, "index.html"):
            self.push()
        self.assertEqual(self.show("index.html"), "mine")

    def test_a_folder_it_did_not_publish_is_not_replaced_by_a_file(self):
        self.seed(BRANCH, {"index.html/mine.txt": "mine"})
        with self.assertRaises(SystemExit):
            self.push()
        self.assertEqual(self.show("index.html/mine.txt"), "mine")

    def test_a_file_can_become_a_folder(self):
        write(self.plugin, {"site/a": "file"})
        self.push()
        (self.plugin / "site/a").unlink()
        write(self.plugin, {"site/a/b": "now a folder"})
        self.push()
        self.assertEqual(self.show("a/b"), "now a folder")


class Wait(unittest.TestCase):
    def wait(self, *states):
        states, out = iter(states), io.StringIO()
        with contextlib.redirect_stdout(out):
            code = wait("open-chorus", "abc", state=lambda *_: next(states), attempts=3, sleep=lambda _: None)
        return code, out.getvalue()

    def test_it_waits_until_the_commit_is_deployed(self):
        code, out = self.wait(None, "in_progress", "success")
        self.assertEqual(code, 0)
        self.assertIn("https://hamelatoire-plugins.github.io/open-chorus/", out)

    def test_a_failed_deployment_fails_and_a_missing_one_warns_about_the_settings(self):
        self.assertEqual(self.wait("failure")[0], 1)
        code, out = self.wait(None, None, None)
        self.assertEqual(code, 0)
        self.assertRegex(out, "::warning::.*gh-pages")


if __name__ == "__main__":
    unittest.main()
