"""Tests for affected.py: python3 -m unittest discover -s scripts"""

import unittest

from affected import affected, packages_from_metadata, split


def metadata(*packages):
    """Cargo metadata for packages given as (name, directory, [path dependencies])."""
    root = "/repo"
    entries = [{
        "id": f"{name} 0.1.0",
        "name": name,
        "manifest_path": f"{root}/{directory}/Cargo.toml",
        "dependencies": [{"name": d, "path": f"{root}/crates/{d}"} for d in deps]
        + [{"name": "serde"}],
    } for name, directory, deps in packages]
    return {"workspace_root": root, "workspace_members": [e["id"] for e in entries], "packages": entries}


PACKAGES = packages_from_metadata(metadata(
    ("xtask", "xtask", []),
    ("presets", "crates/presets", []),
    ("dynamics", "crates/dynamics", []),
    ("compressor", "plugins/open-compressor", ["presets", "dynamics"]),
    ("chorus", "plugins/open-chorus", ["presets"]),
    ("tuner", "plugins/open-guitar-tuner", []),
))


class Affected(unittest.TestCase):
    def check(self, changed, everything, plugins, crates=()):
        all_, names = affected(PACKAGES, changed)
        self.assertEqual(all_, everything)
        self.assertEqual(split(PACKAGES, names), (sorted(plugins), sorted(crates)))

    def test_a_plugins_own_file_affects_only_that_plugin(self):
        self.check(["plugins/open-chorus/src/lib.rs"], False, ["chorus"])

    def test_a_shared_crate_affects_every_plugin_that_uses_it(self):
        self.check(["crates/presets/src/lib.rs"], False, ["chorus", "compressor"], ["presets"])
        self.check(["crates/dynamics/src/lib.rs"], False, ["compressor"], ["dynamics"])

    def test_documentation_and_websites_affect_nothing(self):
        self.check(["README.md", "docs/adr/0001-x.md", "plugins/open-chorus/site/index.html",
                    "plugins/open-chorus/docs/screenshots/a.png", "plugins/open-chorus/AGENTS.md",
                    ".github/workflows/pages.yml", ".github/workflows/auto-author-assign.yml",
                    "plugins/.gitkeep"], False, [])

    def test_the_linters_affect_nothing(self):
        self.check([".github/workflows/lint.yml", ".github/actionlint.yaml", "scripts/lint.py",
                    "scripts/test_lint.py", "rustfmt.toml"], False, [])

    def test_the_workspace_and_the_build_affect_everything(self):
        for path in ["Cargo.toml", "Cargo.lock", "xtask/src/main.rs", "bundler.toml",
                     ".github/workflows/build.yml", "scripts/affected.py", ".cargo/config.toml"]:
            with self.subTest(path=path):
                self.check([path], True, ["chorus", "compressor", "tuner"], ["dynamics", "presets"])

    def test_a_directory_with_no_package_affects_everything(self):
        self.check(["plugins/open-new/src/lib.rs"], True, ["chorus", "compressor", "tuner"], ["dynamics", "presets"])

    def test_a_package_whose_name_prefixes_another_is_not_confused_with_it(self):
        packages = packages_from_metadata(metadata(("a", "plugins/open-a", []), ("ab", "plugins/open-ab", [])))
        self.assertEqual(affected(packages, ["plugins/open-ab/src/lib.rs"]), (False, {"ab"}))

    def test_no_change_affects_nothing(self):
        self.check([], False, [])


if __name__ == "__main__":
    unittest.main()
