"""Tests for identities.py, and the check itself on this repository's plugins (ADR 0010, ADR 0015)."""

import contextlib
import io
import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from identities import RECORD, clashes, collect, main


def plugin(root, repo, crate, clap, vst3, au=None, app_id=None, au_identifier=None):
    folder = root / "plugins" / repo
    (folder / "src").mkdir(parents=True)
    (folder / "Cargo.toml").write_text(f'[package]\nname = "{crate}"\n')
    (folder / "src/lib.rs").write_text(
        f'impl ClapPlugin for P {{\n    const CLAP_ID: &\'static str = "{clap}";\n}}\n'
        f'impl Vst3Plugin for P {{\n    const VST3_CLASS_ID: [u8; 16] = *b"{vst3}";\n}}\n')
    if au:
        (folder / "au").mkdir()
        (folder / "au/CMakeLists.txt").write_text(
            'target_add_auv2_wrapper(\n    TARGET x\n    INSTRUMENT_TYPE "aufx"\n'
            f'    BUNDLE_IDENTIFIER "{au_identifier or clap}"\n    MANUFACTURER_CODE "Hmlt"\n    SUBTYPE_CODE "{au}"\n)\n')
    if app_id:
        (folder / "installer/windows").mkdir(parents=True)
        (folder / "installer/windows/x.iss").write_text(f"[Setup]\nAppId={{{{{app_id}}}\n")


def packaged_plugin(root, repo="open-a"):
    """A plugin with every kind of packaging identity, written as the plugins' own scripts write them."""
    plugin(root, repo, "a", "com.h.a", "HamelatoireOpenA", "Aaaa", "11111111-1111-1111-1111-111111111111")
    folder = root / "plugins" / repo
    with (folder / "au/CMakeLists.txt").open("a") as cmake:
        cmake.write(
            'if (CMAKE_GENERATOR STREQUAL "Xcode")\n'
            '    target_add_auv3_wrapper(\n        TARGET y\n        BUNDLE_IDENTIFIER "com.h.a-auv3.extension"\n'
            '        INSTRUMENT_TYPE "aufx"\n        MANUFACTURER_CODE "Hmlt"\n        SUBTYPE_CODE "Aaa3"\n    )\n'
            '    target_add_auv3_standalone_wrapper(\n        TARGET z\n        BUNDLE_IDENTIFIER "com.h.a-auv3"\n'
            '        AU_TYPE "aufx"\n        AU_SUBTYPE "Aaa3"\n        AU_MANUFACTURER "Hmlt"\n    )\nendif()\n')
    for path, text in {
        "macos/build.sh": f'repo={repo}\nidentifier() {{ echo "com.h.$repo.$1"; }}\nfor format in vst3 clap au auv3; do\ndone\n',
        "linux/build.sh": f"repo={repo}\nPackage: $repo\nName: $repo\npkgname=$repo\n",
        "app/package.sh": f"<key>CFBundleIdentifier</key><string>com.h.{repo}.app</string>\n",
    }.items():
        (folder / "installer" / path).parent.mkdir()
        (folder / "installer" / path).write_text(text)


class Case(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "bundler.toml").write_text('[a]\nname = "OpenA"\n\n[b]\nname = "OpenB"\n')
        self.git("init", "--quiet")
        self.merge_to_main()

    def git(self, *args):
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=t", "-c", "user.email=t@example.com",
                        "-c", "commit.gpgsign=false", *args], check=True, capture_output=True)

    def merge_to_main(self):
        self.git("add", "--all")
        self.git("commit", "--quiet", "--allow-empty", "--message", "x")
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")

    def run_main(self, *args):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = main(list(args), root=self.root)
        return code, out.getvalue()


class Identities(Case):
    def test_distinct_plugins_pass(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", "Aaaa", "11111111-1111-1111-1111-111111111111")
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB", "Bbbb", "22222222-2222-2222-2222-222222222222")
        self.assertEqual(self.run_main("--record")[0], 0)

    def test_a_shared_au_code_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", "Sseq")
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB", "Sseq")
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a and open-b share the AU code aufx Hmlt Sseq", out)

    def test_a_shared_au_bundle_identifier_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", "Aaaa")
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB", "Bbbb", au_identifier="com.h.a")
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a and open-b share the AU bundle identifier com.h.a", out)

    def test_an_au_whose_bundle_identifier_cant_be_read_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", "Aaaa")
        cmake = self.root / "plugins/open-a/au/CMakeLists.txt"
        cmake.write_text(cmake.read_text().replace("BUNDLE_IDENTIFIER", "IDENTIFIER"))
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a: no au_identifier found", out)

    def test_a_shared_app_id_fails_whatever_its_case(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", app_id="0ded7d12-efaf-4777-80b4-f9a36af892d6")
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB", app_id="0DED7D12-EFAF-4777-80B4-F9A36AF892D6")
        self.assertEqual([c[0] for c in clashes(collect(self.root)[0])], ["installer AppId"])

    def test_a_crate_with_no_bundler_entry_bundles_under_its_own_name(self):
        plugin(self.root, "open-c", "c", "com.h.c", "HamelatoireOpenC")
        self.assertEqual(collect(self.root)[0]["open-c"]["bundle name"], ["c"])

    def test_a_plugin_whose_ids_cant_be_read_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA")
        (self.root / "plugins/open-a/src/lib.rs").write_text("pub const ID: &str = \"x\";\n")
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a: no CLAP ID found", out)


class Registry(Case):
    """The CLAP and VST3 IDs in the record, and its entry for the bundle (ADR 0010)."""

    BUNDLE = {"windows_app_id": "99999999-9999-9999-9999-999999999999", "linux_package": "open-plugins-bundle", "checked_release": "0.3.12"}

    def setUp(self):
        super().setUp()
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA")
        self.write_record({"open-plugins-bundle": self.BUNDLE})
        self.assertEqual(self.run_main("--record")[0], 0)
        self.merge_to_main()

    def record(self):
        return json.loads((self.root / RECORD).read_text())

    def write_record(self, record):
        (self.root / RECORD).parent.mkdir(exist_ok=True)
        (self.root / RECORD).write_text(json.dumps(record))

    def rename(self, old, new):
        source = self.root / "plugins/open-a/src/lib.rs"
        self.assertIn(old, source.read_text())
        source.write_text(source.read_text().replace(old, new))

    def test_a_plugin_without_packages_is_recorded_too(self):
        self.assertEqual(self.record(), {
            "open-a": {"clap_id": "com.h.a", "vst3_class_id": "HamelatoireOpenA"}, "open-plugins-bundle": self.BUNDLE})

    def test_a_plugin_with_no_entry_fails(self):
        self.write_record({"open-plugins-bundle": self.BUNDLE})
        self.assertIn("open-a: clap_id com.h.a isn't in packaging/identities.json", self.run_main()[1])

    def test_a_changed_id_fails_with_the_old_and_new_values(self):
        for old, new, key in ("com.h.a", "com.h.x", "clap_id"), ("HamelatoireOpenA", "HamelatoireOpenX", "vst3_class_id"):
            with self.subTest(key):
                self.rename(old, new)
                code, out = self.run_main()
                self.assertEqual(code, 1)
                self.assertIn(f"open-a: {key} changed from {old} to {new}", out)
                self.rename(new, old)

    def test_recording_never_changes_a_released_plugins_ids(self):
        self.git("tag", "open-a/v0.1.0")
        self.rename("com.h.a", "com.h.x")
        self.assertEqual(self.run_main("--record")[0], 1)
        self.assertEqual(self.record()["open-a"]["clap_id"], "com.h.a")

    def test_two_clap_ids_in_one_plugin_fail(self):
        (self.root / "plugins/open-a/src/other.rs").write_text('const CLAP_ID: &str = "com.h.other";\n')
        self.assertIn("open-a: more than one CLAP ID in src/: com.h.a, com.h.other", self.run_main()[1])

    def test_a_plugin_that_takes_the_bundles_app_id_fails(self):
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB", app_id=self.BUNDLE["windows_app_id"])
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-b and open-plugins-bundle share the installer AppId 99999999-", out)

    def test_the_bundles_entry_never_changes(self):
        self.write_record({**self.record(), "open-plugins-bundle": {**self.BUNDLE, "linux_package": "x"}})
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-plugins-bundle: packaging/identities.json has x for linux_package", out)


class Record(Case):
    """The packaging identities against packaging/identities.json."""

    # Where each identity is, and a change to it. The key is the one in the record.
    CHANGES = {
        "au_code": ("au/CMakeLists.txt", '"Aaaa"', '"Aaab"'),
        "au_identifier": ("au/CMakeLists.txt", '"com.h.a"', '"com.h.x"'),
        "auv3_code": ("au/CMakeLists.txt", '"Aaa3"', '"Aax3"'),
        "auv3_identifier": ("au/CMakeLists.txt", '"com.h.a-auv3"', '"com.h.x-auv3"'),
        "auv3_extension_identifier": ("au/CMakeLists.txt", "auv3.extension", "auv3.appex"),
        "windows_app_id": ("installer/windows/x.iss", "11111111-", "33333333-"),
        "macos_package_vst3": ("installer/macos/build.sh", "com.h.$repo.$1", "com.x.$repo.$1"),
        "macos_package_clap": ("installer/macos/build.sh", "com.h.$repo.$1", "com.h.$repo-$1"),
        "macos_package_au": ("installer/macos/build.sh", "repo=open-a", "repo=open-x"),
        "macos_package_auv3": ("installer/macos/build.sh", "com.h.", "org.h."),
        "linux_package": ("installer/linux/build.sh", "repo=open-a", "repo=open-x"),
        "macos_app_identifier": ("installer/app/package.sh", ".app<", ".application<"),
    }

    def setUp(self):
        super().setUp()
        packaged_plugin(self.root)
        self.assertEqual(self.run_main("--record"), (0, "1 plugins, no shared identities. 1 are packaged, all as recorded.\n"))
        self.merge_to_main()

    def replace(self, path, old, new):
        path = self.root / "plugins/open-a" / path
        text = path.read_text()
        self.assertIn(old, text)
        path.write_text(text.replace(old, new))

    def record(self):
        return json.loads((self.root / RECORD).read_text())

    def write_record(self, record):
        (self.root / RECORD).write_text(json.dumps(record))

    def release(self):
        self.write_record({"open-a": {**self.record()["open-a"], "checked_release": "1.0.0"}})
        self.merge_to_main()

    def test_every_kind_is_recorded(self):
        self.assertEqual(self.record()["open-a"], {
            "clap_id": "com.h.a", "vst3_class_id": "HamelatoireOpenA",
            "au_code": "aufx Hmlt Aaaa", "au_identifier": "com.h.a", "auv3_code": "aufx Hmlt Aaa3",
            "auv3_identifier": "com.h.a-auv3", "auv3_extension_identifier": "com.h.a-auv3.extension",
            "windows_app_id": "11111111-1111-1111-1111-111111111111",
            "macos_package_vst3": "com.h.open-a.vst3", "macos_package_clap": "com.h.open-a.clap",
            "macos_package_au": "com.h.open-a.au", "macos_package_auv3": "com.h.open-a.auv3",
            "linux_package": "open-a", "macos_app_identifier": "com.h.open-a.app"})
        self.assertEqual(self.record()["open-a"].keys(), {"clap_id", "vst3_class_id", *self.CHANGES})

    def test_a_change_to_any_kind_fails_with_the_old_and_new_values(self):
        for key, (path, old, new) in self.CHANGES.items():
            with self.subTest(key):
                self.replace(path, old, new)
                code, out = self.run_main()
                self.assertEqual(code, 1)
                self.assertRegex(out, f"open-a: {key} changed from {self.record()['open-a'][key]} to ")
                self.replace(path, new, old)

    def test_an_identity_that_cant_be_read_fails(self):
        for path, old, new, key in (
            ("au/CMakeLists.txt", 'SUBTYPE_CODE "Aaaa"', "SUBTYPE_CODE ${CODE}", "au_code"),
            ("au/CMakeLists.txt", 'AU_SUBTYPE "Aaa3"', 'AU_SUBTYPE "Aaa4"', "auv3_code"),
            ("installer/windows/x.iss", "AppId", "Id", "windows_app_id"),
            ("installer/macos/build.sh", "identifier()", "id()", "macos_package"),
            ("installer/macos/build.sh", "com.h.$repo", "com.h.$name", "macos_package_vst3"),
            ("installer/linux/build.sh", "Name: $repo", "Name: other", "linux_package"),
        ):
            with self.subTest(new):
                self.replace(path, old, new)
                code, out = self.run_main()
                self.assertEqual(code, 1)
                self.assertIn(f"open-a: no {key} found", out)
                self.replace(path, new, old)

    def test_a_removed_or_new_identity_fails(self):
        script = self.root / "plugins/open-a/installer/linux/build.sh"
        text = script.read_text()
        script.unlink()
        self.assertIn("open-a: linux_package is missing, and was open-a", self.run_main()[1])
        script.write_text(text)
        record = self.record()
        del record["open-a"]["linux_package"]
        self.write_record(record)
        self.assertIn("open-a: linux_package open-a isn't in packaging/identities.json", self.run_main()[1])

    def test_a_shared_package_name_fails(self):
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB")
        (self.root / "plugins/open-b/installer/linux").mkdir(parents=True)
        (self.root / "plugins/open-b/installer/linux/build.sh").write_text("repo=open-a\nPackage: $repo\nName: $repo\npkgname=$repo\n")
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-a and open-b share the Linux package name open-a", out)

    def test_an_unreleased_plugin_can_change_with_its_record(self):
        self.replace(*self.CHANGES["linux_package"])
        self.assertEqual(self.run_main("--record")[0], 0)
        self.assertEqual(self.record()["open-a"]["linux_package"], "open-x")

    def test_recording_never_changes_a_released_plugin(self):
        self.release()
        self.replace(*self.CHANGES["linux_package"])
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-a: linux_package changed from open-a to open-x", out)
        self.assertEqual(self.record()["open-a"]["linux_package"], "open-a")

    def test_editing_a_released_plugin_and_its_record_together_fails(self):
        self.release()
        self.replace(*self.CHANGES["linux_package"])
        # Even with the mark that it was released taken out.
        entry = {**self.record()["open-a"], "linux_package": "open-x"}
        del entry["checked_release"]
        self.write_record({"open-a": entry})
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-a: packaging/identities.json has open-x for linux_package, and open-a on main", out)

    def test_a_release_tag_here_freezes_a_plugin_too(self):
        self.git("tag", "open-a/v0.1.0")
        self.replace(*self.CHANGES["linux_package"])
        self.write_record({"open-a": {**self.record()["open-a"], "linux_package": "open-x"}})
        self.assertEqual(self.run_main()[0], 1)

    def test_a_released_plugin_can_gain_an_identity(self):
        self.release()
        record = self.record()
        del record["open-a"]["macos_app_identifier"]
        self.write_record(record)
        self.merge_to_main()
        self.assertEqual(self.run_main("--record")[0], 0)
        self.assertEqual(self.record()["open-a"]["macos_app_identifier"], "com.h.open-a.app")
        self.assertEqual(self.record()["open-a"]["checked_release"], "1.0.0")

    def test_without_origin_main_it_fails(self):
        self.git("update-ref", "-d", "refs/remotes/origin/main")
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("Can't compare packaging/identities.json with origin/main", out)


class SharedScripts(Case):
    """A plugin whose identities are in a packaging.toml (ADR 0015)."""

    TOML = ('title = "Open A"\nsummary = "A"\ndescription = "A"\nau_type = "aufx"\nau_subtype = "Aaaa"\nau_identifier = "com.h.a"\n'
            'windows_app_id = "11111111-1111-1111-1111-111111111111"\nmacos_package = "com.h.open-a"\nlinux_package = "open-a"\n')
    AUV3 = 'auv3_subtype = "Aaa3"\nauv3_identifier = "com.h.a-auv3"\nauv3_file_access = "yes"\n'

    def switch(self, toml, auv3=False):
        """Records a plugin with its own scripts, then moves it to the shared ones."""
        packaged_plugin(self.root)
        folder = self.root / "plugins/open-a"
        cmake = folder / "au/CMakeLists.txt"
        if not auv3:
            cmake.write_text(cmake.read_text().split("if (CMAKE_GENERATOR")[0])
        self.assertEqual(self.run_main("--record")[0], 0)
        self.merge_to_main()
        for own in ("au", "installer/macos", "installer/windows", "installer/linux"):
            shutil.rmtree(folder / own)
        (folder / "packaging.toml").write_text(toml)

    def test_switching_with_the_same_identities_passes(self):
        self.switch(self.TOML)
        self.assertEqual(self.run_main(), (0, "1 plugins, no shared identities. 1 are packaged, all as recorded.\n"))

    def test_switching_with_a_changed_identity_fails(self):
        for old, new, key in ('"Aaaa"', '"Aaab"', "au_code"), ('"aufx"', '"aumf"', "au_code"), ('"com.h.a"', '"com.h.b"', "au_identifier"), \
                ('"11111111', '"33333333', "windows_app_id"), ('"com.h.open-a"', '"com.h.a"', "macos_package_vst3"), \
                ('package = "open-a"', 'package = "a"', "linux_package"):
            with self.subTest(new):
                if not (self.root / "plugins/open-a").exists():
                    self.switch(self.TOML)
                (self.root / "plugins/open-a/packaging.toml").write_text(self.TOML.replace(old, new))
                code, out = self.run_main()
                self.assertEqual(code, 1)
                self.assertIn(f"open-a: {key} changed from ", out)

    def test_switching_a_plugin_with_an_auv3_keeps_its_identities(self):
        self.switch(self.TOML + self.AUV3, auv3=True)
        self.assertEqual(self.run_main()[0], 0)
        for old, new, key in ('"Aaa3"', '"Aaa4"', "auv3_code"), ("a-auv3", "b-auv3", "auv3_identifier"), \
                ("a-auv3", "b-auv3", "auv3_extension_identifier"):
            with self.subTest(key):
                (self.root / "plugins/open-a/packaging.toml").write_text(self.TOML + self.AUV3.replace(old, new))
                self.assertIn(f"open-a: {key} changed from ", self.run_main()[1])

    def test_switching_without_the_auv3_fails(self):
        self.switch(self.TOML, auv3=True)
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("auv3_code", out)

    def test_a_wrong_packaging_toml_fails(self):
        self.switch(self.TOML + 'x = "y"\n')
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a/packaging.toml: unknown key x", out)

    def test_old_scripts_left_beside_a_packaging_toml_fail(self):
        self.switch(self.TOML)
        (self.root / "plugins/open-a/au").mkdir()
        self.assertIn("open-a: au/ isn't used beside a packaging.toml: delete it", self.run_main()[1])


class ThisRepository(unittest.TestCase):
    def test_identities_are_unique(self):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = main([])
        self.assertEqual(code, 0, out.getvalue())


if __name__ == "__main__":
    unittest.main()
