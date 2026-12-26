"""Tests for identities.py, and the check itself on this repository's plugins (ADR 0010)."""

import contextlib
import io
import tempfile
import unittest
from pathlib import Path

from identities import clashes, collect, main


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


class Identities(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        (self.root / "bundler.toml").write_text('[a]\nname = "OpenA"\n\n[b]\nname = "OpenB"\n')

    def run_main(self):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            code = main([], root=self.root)
        return code, out.getvalue()

    def test_distinct_plugins_pass(self):
        plugin(self.root, "open-a", "a", "com.h.a", "HamelatoireOpenA", "Aaaa", "11111111-1111-1111-1111-111111111111")
        plugin(self.root, "open-b", "b", "com.h.b", "HamelatoireOpenB", "Bbbb", "22222222-2222-2222-2222-222222222222")
        self.assertEqual(self.run_main()[0], 0)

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
        self.assertIn("open-a: no AU bundle identifier found", out)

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


class ThisRepository(unittest.TestCase):
    def test_identities_are_unique(self):
        plugins, problems = collect()
        self.assertEqual(problems, [])
        self.assertEqual(clashes(plugins), [])


if __name__ == "__main__":
    unittest.main()
