"""Tests for plugin_root.py."""

import tempfile
import unittest
from pathlib import Path

from plugin_root import prepare, takes_arch, wrapper_codes

CMAKE = '''
add_library(gate_auv2 MODULE)
target_add_auv2_wrapper(
    TARGET gate_auv2
    INSTRUMENT_TYPE "aufx"
    MANUFACTURER_NAME "Hamelatoire"
    MANUFACTURER_CODE "Hmlt"
    SUBTYPE_CODE "Gate"
)
if(APPLE)
    target_add_auv3_wrapper(
        TARGET gate_auv3
        INSTRUMENT_TYPE "aufx"
        MANUFACTURER_CODE "Hmlt"
        SUBTYPE_CODE "Gat3"
    )
endif()
'''


class WrapperCodes(unittest.TestCase):
    def test_the_audio_unit_codes_come_from_the_auv2_wrapper(self):
        self.assertEqual(wrapper_codes(CMAKE, "target_add_auv2_wrapper"),
                         {"type": "aufx", "manufacturer": "Hmlt", "subtype": "Gate"})

    def test_the_auv3_codes_come_from_its_own_wrapper(self):
        self.assertEqual(wrapper_codes(CMAKE, "target_add_auv3_wrapper")["subtype"], "Gat3")

    def test_a_missing_wrapper_has_no_codes(self):
        self.assertIsNone(wrapper_codes(CMAKE.split("if(APPLE)")[0], "target_add_auv3_wrapper"))


class TakesArch(unittest.TestCase):
    def test_a_script_with_an_arch_option_takes_it(self):
        self.assertTrue(takes_arch('case $1 in\n        --version) v=$2 ;;\n        --arch) arch=$2; shift 2 ;;\nesac'))

    def test_a_script_without_one_does_not(self):
        self.assertFalse(takes_arch('case $1 in\n        --version) v=$2 ;;\nesac\n# pass --arch aarch64 one day'))


class Prepare(unittest.TestCase):
    def test_a_signed_aax_plugin_comes_along_when_there_is_one(self):
        with tempfile.TemporaryDirectory() as tmp:
            root, bundled = Path(tmp), Path(tmp) / "bundled"
            (root / "plugins/open-guitar-tuner").mkdir(parents=True)
            (bundled / "Tuner.vst3").mkdir(parents=True)
            (bundled / "Tuner.clap").write_text("clap")
            folder = prepare("tuner", bundled, root)
            self.assertEqual(sorted(p.name for p in (folder / "target/bundled").iterdir()), ["Tuner.clap", "Tuner.vst3"])
            (bundled / "Tuner.aaxplugin").mkdir()
            prepare("tuner", bundled, root)
            self.assertTrue((folder / "target/bundled/Tuner.aaxplugin").is_dir())


if __name__ == "__main__":
    unittest.main()
