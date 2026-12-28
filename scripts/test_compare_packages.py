"""Tests for the parts of compare_packages.py that need no packaging tools."""

import contextlib
import io
import lzma
import struct
import tempfile
import unittest
import zlib
from pathlib import Path
from unittest.mock import patch

import compare_packages
from compare_packages import compare_folders, differences, files, inno_header, inno_strings, windows_exe, without_code_hashes


def installer(script):
    """An installer holding `script` as Inno Setup 6.7 compiles it."""
    lzma1 = {"id": lzma.FILTER_LZMA1, "dict_size": 1 << 20, "lc": 3, "lp": 0, "pb": 2}
    raw = struct.pack("<BI", 93, 1 << 20) + lzma.compress(script.encode("utf-16le"), lzma.FORMAT_RAW, filters=[lzma1])
    pieces = b"".join(struct.pack("<I", zlib.crc32(raw[i:i + 4096])) + raw[i:i + 4096] for i in range(0, len(raw), 4096))
    head = struct.pack("<qB", len(pieces), 1)
    return b"MZ" + bytes(500) + b"Inno Setup Setup Data (6.7.0)".ljust(64, b"\0") + bytes(53) + struct.pack("<I", zlib.crc32(head)) + head + pieces


class Compare(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.old, self.new = Path(folder.name) / "old", Path(folder.name) / "new"
        for side in (self.old, self.new):
            (side / "open-a").mkdir(parents=True)

    def compare(self):
        with contextlib.redirect_stdout(io.StringIO()):
            return compare_folders(self.old, self.new)

    def write(self, side, name, script):
        (side / "open-a" / name).write_bytes(installer(script))

    def test_an_installers_script_is_read_from_its_header(self):
        version, raw = inno_header(installer("Open A" * 2000))
        self.assertEqual(version, "Inno Setup Setup Data (6.7.0)")
        self.assertEqual(inno_strings(raw), ["Open A" * 2000])

    def test_equal_packages_pass(self):
        self.write(self.old, "a.exe", "Open A")
        self.write(self.new, "a.exe", "Open A")
        self.assertEqual(self.compare(), [])

    def test_a_changed_installer_script_fails(self):
        self.write(self.old, "a.exe", "AppId=1111")
        self.write(self.new, "a.exe", "AppId=2222")
        found = "\n".join(self.compare())
        self.assertIn("AppId=1111", found)
        self.assertIn("AppId=2222", found)

    def test_a_package_only_one_version_builds_fails(self):
        self.write(self.old, "a.exe", "Open A")
        self.write(self.new, "a.exe", "Open A")
        self.write(self.new, "a-arm64.exe", "Open A")
        self.assertEqual(self.compare(), ["open-a/a-arm64.exe: only the new scripts build it"])

    def test_only_the_new_packages_the_adr_expects_pass(self):
        with patch.object(compare_packages, "READERS", {".deb": lambda path, _: {"x": path.read_bytes()}}):
            for repo, name, expected in (
                    ("open-lofi", "open-lofi-0.4.1-linux-arm64.deb", True), ("open-lofi", "open-lofi-0.4.1-linux-amd64.deb", False),
                    ("open-a", "open-a-0.4.1-linux-arm64.deb", False)):
                with self.subTest(name):
                    for side in (self.old, self.new):
                        (side / "open-a/same.deb").write_bytes(b"1")
                    (self.new / repo).mkdir(exist_ok=True)
                    path = self.new / repo / name
                    path.write_bytes(b"1")
                    self.assertEqual(self.compare(), [] if expected else [f"{repo}/{name}: only the new scripts build it"])
                    path.unlink()

    def test_nothing_to_compare_fails(self):
        with self.assertRaises(SystemExit):
            self.compare()

    def test_an_unreadable_installer_fails(self):
        (self.old / "a.exe").write_bytes(installer("Open A").replace(b"Inno", b"Onni"))
        with self.assertRaises(SystemExit):
            windows_exe(self.old / "a.exe", None)

    def test_only_the_hashes_of_signed_code_are_left_out_of_a_signatures_file_list(self):
        def resources(code, icon):
            return {"files": {"Resources/icon": icon}, "rules": {"^Resources/": True},
                    "files2": {"PlugIns/A.appex": {"cdhash": code, "requirement": code}, "Resources/icon": {"hash2": icon}}}
        old = without_code_hashes(resources(b"1", b"i"))
        self.assertEqual(old, without_code_hashes(resources(b"2", b"i")))
        self.assertNotEqual(old, without_code_hashes(resources(b"1", b"j")))
        self.assertIn("PlugIns/A.appex", old["files2"])

    def test_a_files_contents_mode_and_absence_all_count(self):
        for side in (self.old, self.new):
            (side / "x").write_text("1")
        self.assertEqual(differences(files(self.old), files(self.new)), [])
        (self.new / "x").chmod(0o600)
        self.assertEqual(len(differences(files(self.old), files(self.new))), 1)
        (self.new / "x").write_text("2")
        (self.new / "y").write_text("1")
        self.assertEqual(len(differences(files(self.old), files(self.new))), 2)


class Update(unittest.TestCase):
    """What update() makes of the packages installed before and after."""

    def update(self, before, after):
        with patch.object(compare_packages, "installed", side_effect=[before, after]), \
                patch.object(compare_packages.subprocess, "run"), contextlib.redirect_stdout(io.StringIO()):
            return compare_packages.update(Path("open-a-1.0.0-linux-amd64.deb"), Path("open-a-1.0.1-linux-amd64.deb"), {})

    def test_an_update_in_place_passes(self):
        self.assertEqual(self.update({"open-a": "1.0.0"}, {"open-a": "1.0.1"}), [])

    def test_a_second_copy_fails(self):
        self.assertEqual(len(self.update({"open-a": "1.0.0"}, {"open-a": "1.0.1", "open-a2": "1.0.1"})), 1)

    def test_a_package_left_at_the_old_version_fails(self):
        self.assertEqual(len(self.update({"open-a": "1.0.0"}, {"open-a": "1.0.0"})), 1)

    def test_only_this_plugins_windows_installs_count_but_all_of_them(self):
        def entry(name, version):
            return {"DisplayName": f"{name} version {version}", "DisplayVersion": version}
        entries = {"{1}_is1": entry("Open A", "1.0.1"), "{2}_is1": entry("Open A Plus", "0.3.0"), "{3}_is1": entry("Open A", "1.0.0")}
        with patch.object(compare_packages, "windows_installed", return_value=entries):
            self.assertEqual(compare_packages.installed("exe", {"title": "Open A", "windows_app_id": "1"}),
                             {"{1}_is1": "1.0.1", "{3}_is1": "1.0.0"})

    def test_nothing_installed_fails(self):
        self.assertEqual(len(self.update({}, {})), 1)


if __name__ == "__main__":
    unittest.main()
