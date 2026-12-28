"""Tests for identities.py, and the check itself on this repository's plugins (ADR 0010, ADR 0015)."""

import contextlib
import io
import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from identities import RECORD, clashes, collect, main


def plugin(root, repo, crate, clap, vst3, au=None, app_id=None, au_identifier=None, more=()):
    folder = root / "plugins" / repo
    (folder / "src").mkdir(parents=True)
    (folder / "Cargo.toml").write_text(f'[package]\nname = "{crate}"\n')
    (folder / "src/lib.rs").write_text(
        f'impl ClapPlugin for P {{\n    const CLAP_ID: &\'static str = "{clap}";\n}}\n'
        f'impl Vst3Plugin for P {{\n    const VST3_CLASS_ID: [u8; 16] = *b"{vst3}";\n}}\n')
    lines = ['title = "X"']
    if au:
        lines += ['au_type = "aufx"', f'au_subtype = "{au}"', f'au_identifier = "{au_identifier or clap}"']
    if app_id:
        lines += [f'windows_app_id = "{app_id}"']
    (folder / "packaging.toml").write_text("\n".join([*lines, *more, ""]))


def packaged_plugin(root):
    """A plugin with every kind of packaging identity."""
    plugin(root, "open-a", "a", "com.h.a", "HamelatoireOpenA", "Aaaa", "11111111-1111-1111-1111-111111111111", more=(
        'auv3_subtype = "Aaa3"', 'auv3_identifier = "com.h.a-auv3"', 'auv3_file_access = "yes"', 'macos_package = "com.h.open-a"',
        'summary = "A"', 'description = "A"', 'linux_package = "open-a"'))
    app = root / "plugins/open-a/installer/app"
    app.mkdir(parents=True)
    (app / "package.sh").write_text("<key>CFBundleIdentifier</key><string>com.h.open-a.app</string>\n")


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

    def test_a_packaging_toml_without_part_of_a_format_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", "Aaaa")
        toml = self.root / "plugins/open-a/packaging.toml"
        toml.write_text(toml.read_text().replace("au_identifier", "# au_identifier"))
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a/packaging.toml: the Audio Unit has no au_identifier", out)

    def test_a_wrong_packaging_toml_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", more=('x = "y"',))
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a/packaging.toml: unknown key x", out)

    def test_a_plugin_with_scripts_of_its_own_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA")
        for own in "au", "installer/macos", "installer/windows", "installer/linux":
            with self.subTest(own):
                (self.root / "plugins/open-a" / own).mkdir(parents=True)
                code, out = self.run_main()
                self.assertEqual(code, 1)
                self.assertIn(f"open-a: nothing runs {own}/", out)
                (self.root / "plugins/open-a" / own).rmdir()

    def test_a_shared_app_id_fails(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", app_id="0DED7D12-EFAF-4777-80B4-F9A36AF892D6")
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

    # Where each identity is, a change to it, and the keys of the record that change with it.
    CHANGES = [
        ("packaging.toml", '"aufx"', '"aumf"', ["au_code", "auv3_code"]),
        ("packaging.toml", '"Aaaa"', '"Aaab"', ["au_code"]),
        ("packaging.toml", '"com.h.a"', '"com.h.x"', ["au_identifier"]),
        ("packaging.toml", '"Aaa3"', '"Aax3"', ["auv3_code"]),
        ("packaging.toml", '"com.h.a-auv3"', '"com.h.x-auv3"', ["auv3_identifier", "auv3_extension_identifier"]),
        ("packaging.toml", "11111111-", "33333333-", ["windows_app_id"]),
        ("packaging.toml", '"com.h.open-a"', '"com.h.open-x"', ["macos_package_vst3", "macos_package_clap", "macos_package_au", "macos_package_auv3"]),
        ("packaging.toml", 'linux_package = "open-a"', 'linux_package = "open-x"', ["linux_package"]),
        ("installer/app/package.sh", ".app<", ".application<", ["macos_app_identifier"]),
    ]
    LINUX = CHANGES[-2][:3]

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
        self.assertEqual(self.record()["open-a"].keys(),
                         {"clap_id", "vst3_class_id", *(key for *_, keys in self.CHANGES for key in keys)})

    def test_a_change_to_any_kind_fails_with_the_old_and_new_values(self):
        for path, old, new, keys in self.CHANGES:
            with self.subTest(new):
                self.replace(path, old, new)
                code, out = self.run_main()
                self.assertEqual(code, 1)
                for key in keys:
                    self.assertRegex(out, f"open-a: {key} changed from {self.record()['open-a'][key]} to ")
                self.assertEqual(out.count(" changed from "), len(keys))
                self.replace(path, new, old)

    def test_a_desktop_app_whose_identifier_cant_be_read_fails(self):
        self.replace("installer/app/package.sh", "com.h.open-a.app", "$id")
        code, out = self.run_main()
        self.assertEqual(code, 1)
        self.assertIn("open-a: no macos_app_identifier found", out)

    def test_a_removed_or_new_identity_fails(self):
        self.replace("packaging.toml", 'windows_app_id = "', '# windows_app_id = "')
        self.assertIn("open-a: windows_app_id is missing, and was 11111111-", self.run_main()[1])
        self.replace("packaging.toml", '# windows_app_id = "', 'windows_app_id = "')
        record = self.record()
        del record["open-a"]["linux_package"]
        self.write_record(record)
        self.assertIn("open-a: linux_package open-a isn't in packaging/identities.json", self.run_main()[1])

    def test_recording_keeps_the_order_of_what_was_there(self):
        record = self.record()
        record["open-a"] = dict(reversed(record["open-a"].items()))
        del record["open-a"]["linux_package"]
        self.write_record(record)
        self.assertEqual(self.run_main("--record")[0], 0)
        self.assertEqual(list(self.record()["open-a"]), [*record["open-a"], "linux_package"])

    def test_a_shared_package_name_fails(self):
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB",
               more=('summary = "B"', 'description = "B"', 'linux_package = "open-a"'))
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-a and open-b share the Linux package name open-a", out)

    def test_an_unreleased_plugin_can_change_with_its_record(self):
        self.replace(*self.LINUX)
        self.assertEqual(self.run_main("--record")[0], 0)
        self.assertEqual(self.record()["open-a"]["linux_package"], "open-x")

    def test_recording_never_changes_a_released_plugin(self):
        self.release()
        self.replace(*self.LINUX)
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-a: linux_package changed from open-a to open-x", out)
        self.assertEqual(self.record()["open-a"]["linux_package"], "open-a")

    def test_editing_a_released_plugin_and_its_record_together_fails(self):
        self.release()
        self.replace(*self.LINUX)
        # Even with the mark that it was released taken out.
        entry = {**self.record()["open-a"], "linux_package": "open-x"}
        del entry["checked_release"]
        self.write_record({"open-a": entry})
        code, out = self.run_main("--record")
        self.assertEqual(code, 1)
        self.assertIn("open-a: packaging/identities.json has open-x for linux_package, and open-a on main", out)

    def test_a_release_tag_here_freezes_a_plugin_too(self):
        self.git("tag", "open-a/v0.1.0")
        self.replace(*self.LINUX)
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


class ThisRepository(unittest.TestCase):
    def test_identities_are_unique(self):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = main([])
        self.assertEqual(code, 0, out.getvalue())


if __name__ == "__main__":
    unittest.main()
