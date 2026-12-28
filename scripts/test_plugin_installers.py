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


if __name__ == "__main__":
    unittest.main()
