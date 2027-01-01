"""Tests for plugin_installers.py: python3 -m unittest discover -s scripts"""

import tempfile
import unittest
from pathlib import Path
from unittest import mock

import plugin_installers


class DesktopApp(unittest.TestCase):
    def test_the_app_is_built_with_the_bash_on_the_path(self):
        """On Windows a bare `bash` starts the Windows Subsystem for Linux, which a runner has no system for."""
        with tempfile.TemporaryDirectory() as temporary:
            with mock.patch.object(plugin_installers.shutil, "which", return_value="C:/Git/usr/bin/bash.exe"), \
                 mock.patch.object(plugin_installers, "collect"), \
                 mock.patch.object(plugin_installers, "run") as run:
                plugin_installers.app({"app": True}, Path(temporary), {}, Path(temporary))
        self.assertEqual(run.call_args.args[0][0], "C:/Git/usr/bin/bash.exe")


class WindowsInstallers(unittest.TestCase):
    def test_a_release_is_signed_only_if_a_plugin_in_it_has_a_windows_installer(self):
        with mock.patch.object(plugin_installers, "describe", side_effect=lambda crate: {"windows_installer": crate == "gate"}):
            self.assertFalse(plugin_installers.any_windows_installer(""))
            self.assertFalse(plugin_installers.any_windows_installer("-p plain"))
            self.assertTrue(plugin_installers.any_windows_installer("-p plain -p gate"))

    def test_the_signing_job_asks_for_it(self):
        workflow = (plugin_installers.ROOT / ".github/workflows/build.yml").read_text(encoding="utf-8")
        job = workflow[workflow.index("\n  sign:\n"):workflow.index("\n  package:\n")]
        self.assertIn("needs.affected.outputs.windows_installers == 'true'", job)


if __name__ == "__main__":
    unittest.main()
