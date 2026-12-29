"""Tests for affected.py: python3 -m unittest discover -s scripts"""

import unittest
from unittest.mock import patch

import affected as module
from affected import affected, named, needs_mac, packages_from_metadata, split


def metadata(*packages):
    """Cargo metadata for packages given as (name, directory, [path dependencies], [path dev-dependencies]).

    The dev-dependencies can be left out."""
    root = "/repo"
    entries = [{
        "id": f"{name} 0.1.0",
        "name": name,
        "manifest_path": f"{root}/{directory}/Cargo.toml",
        "dependencies": [{"name": d, "kind": kind, "path": f"{root}/crates/{d}"}
                         for kind, names in zip((None, "dev"), (deps, *dev)) for d in names]
        + [{"name": "serde", "kind": None}],
    } for name, directory, deps, *dev in packages]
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
                    ".github/workflows/updates.yml", ".github/workflows/labels.yml",
                    "plugins/.gitkeep"], False, [])

    def test_the_bundle_affects_nothing(self):
        self.check(["bundle/plugins.json", "bundle/installer/windows/bundle.iss", "bundle/installer/linux/build.sh",
                    "bundle/.github/workflows/build.yml", "bundle/COPYING"], False, [])
        self.check(["bundle/plugins.json", "plugins/open-chorus/src/lib.rs"], False, ["chorus"])

    def test_the_bundle_is_only_the_directory_at_the_root(self):
        self.check(["plugins/open-chorus/bundle/x.rs"], False, ["chorus"])
        self.check(["bundler.toml"], True, ["chorus", "compressor", "tuner"], ["dynamics", "presets"])

    def test_the_linters_affect_nothing(self):
        self.check([".github/workflows/lint.yml", ".github/actionlint.yaml", "scripts/lint.py",
                    "scripts/test_lint.py", "rustfmt.toml"], False, [])

    def test_scripts_no_build_runs_affect_nothing(self):
        self.check(["scripts/test_affected.py", "scripts/publish_site.py", "scripts/hub_site.py", "scripts/hub_cards.py", ".github/workflows/hub-cards.yml", "scripts/update_files.py", "scripts/publish_release.py", "scripts/patch_notes.py", "scripts/pr_labels.py",
                    "scripts/release_plan.py", "scripts/check_assets.py", "scripts/identities.py",
                    "scripts/wire_manifest.py", "scripts/retire_home.py", "scripts/move-plugin.sh", "packaging/identities.json", "hub/index.html"], False, [])

    def test_the_shared_packaging_scripts_affect_the_plugins_that_use_them(self):
        with patch.object(module, "packaged_here", lambda directory: directory == "plugins/open-chorus"):
            self.check(["packaging/macos/build.sh"], False, ["chorus"])

    def test_scripts_the_build_runs_and_new_ones_affect_everything(self):
        for name in ["affected", "package", "plugin_installers", "plugin_packaging", "plugin_root", "set_version", "something_new"]:
            with self.subTest(name=name):
                self.assertTrue(affected(PACKAGES, [f"scripts/{name}.py"])[0])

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

    def test_an_app_inside_a_plugin_counts_as_the_plugin(self):
        packages = packages_from_metadata(metadata(
            ("xtask", "xtask", []), ("eq", "plugins/open-eq", []),
            ("tuner", "plugins/open-tuner", []), ("tuner-mic", "plugins/open-tuner/tuner-mic", ["tuner"])))
        for path in ("plugins/open-tuner/tuner-mic/src/main.rs", "plugins/open-tuner/src/lib.rs"):
            self.assertEqual(affected(packages, [path]), (False, {"tuner"}))
        everything, names = affected(packages, ["Cargo.toml"])
        self.assertTrue(everything)
        self.assertEqual(split(packages, names), (["eq", "tuner"], []))

    def test_a_crate_used_only_in_tests_affects_its_users(self):
        packages = packages_from_metadata(metadata(
            ("conformance", "crates/conformance", []), ("chorus", "plugins/open-chorus", [], ["conformance"])))
        self.assertEqual(affected(packages, ["crates/conformance/src/lib.rs"]), (False, {"conformance", "chorus"}))

    def test_a_pull_request_builds_macos_only_for_what_a_mac_checks(self):
        for path in ["plugins/open-guitar-tuner/installer/app/package.sh", "packaging/au/build.sh",
                     "plugins/open-limiter/packaging.toml", "scripts/plugin_installers.py", "scripts/something_new.py", "xtask/src/main.rs",
                     ".github/workflows/build.yml"]:
            with self.subTest(path=path):
                self.assertTrue(needs_mac(["docs/roadmap.md", path]))
        self.assertFalse(needs_mac([
            "plugins/open-gate/src/lib.rs", "crates/presets/src/lib.rs", "Cargo.toml", "Cargo.lock", "bundler.toml",
            "plugins/open-guitar-tuner/aax/build.sh",
            "scripts/lint.py", "scripts/adr_lint.py", "scripts/test_affected.py", "packaging/identities.json", "packaging/README.md"]))
        self.assertFalse(needs_mac([]))

    def test_no_change_affects_nothing(self):
        self.check([], False, [])


def lock(entries, header="version = 4\n\n", own=PACKAGES):
    """A Cargo.lock from {"name version": [dependencies]}. The workspace's `own` packages have no source."""
    blocks = []
    for package, deps in entries.items():
        name, version = package.split()
        block = f'[[package]]\nname = "{name}"\nversion = "{version}"\n'
        if name not in own:
            block += f'source = "registry+x"\nchecksum = "{name}{version}"\n'
        if deps:
            block += "dependencies = [\n" + "".join(f' "{d}",\n' for d in deps) + "]\n"
        blocks.append(block)
    return header + "\n".join(blocks)


LOCK = {
    "chorus 0.1.0": ["presets"],
    "compressor 0.1.0": ["dynamics", "presets"],
    "dynamics 0.1.0": [],
    "fft 1.0.0": ["maths"],
    "maths 1.0.0": [],
    "presets 0.1.0": ["serde"],
    "serde 1.0.0": [],
    "toml 1.0.0": [],
    "tuner 0.1.0": ["fft"],
    "xtask 0.1.0": ["toml"],
}
BUNDLER = '# Names.\n[chorus]\nname = "Chorus"\n[tuner]\nname = "Tuner"\n'


class Compared(unittest.TestCase):
    """Cargo.lock and bundler.toml, compared entry by entry."""

    def check(self, path, before, after, expected):
        """`expected` is the affected packages, or None for everything."""
        everything, names = affected(PACKAGES, [path], lambda _: (before, after))
        self.assertEqual(everything, expected is None)
        self.assertEqual(names, set(PACKAGES) if expected is None else set(expected))

    def check_lock(self, changes, expected):
        after = {k: v for k, v in {**LOCK, **changes}.items() if v is not None}
        self.check("Cargo.lock", lock(LOCK), lock(after), expected)

    def test_an_updated_dependency_affects_what_uses_it_even_indirectly(self):
        self.check_lock({"maths 1.0.0": None, "maths 1.0.1": []}, ["tuner"])
        self.check_lock({"serde 1.0.0": None, "serde 1.0.1": []}, ["presets", "chorus", "compressor"])

    def test_a_new_checksum_affects_what_uses_the_package(self):
        self.check("Cargo.lock", lock(LOCK), lock(LOCK).replace("maths1.0.0", "other"), ["tuner"])

    def test_a_new_dependency_affects_what_gained_it(self):
        self.check_lock({"dynamics 0.1.0": ["maths"]}, ["dynamics", "compressor"])

    def test_a_package_new_to_the_lock_is_the_only_one_affected(self):
        before = {k: v for k, v in LOCK.items() if k != "chorus 0.1.0"}
        self.check("Cargo.lock", lock(before), lock(LOCK), ["chorus"])

    def test_a_second_version_elsewhere_doesnt_affect_the_users_of_the_first(self):
        # Cargo then writes "maths 1.0.0" where it wrote "maths".
        self.check_lock({"maths 2.0.0": [], "fft 1.0.0": ["maths 1.0.0"], "dynamics 0.1.0": ["maths 2.0.0"]},
                        ["dynamics", "compressor"])

    def test_a_change_to_what_xtask_uses_affects_everything(self):
        self.check_lock({"toml 1.0.0": None, "toml 1.0.1": []}, None)

    def test_dependencies_that_go_round_in_a_circle_are_followed_once(self):
        circle = {**LOCK, "maths 1.0.0": ["fft"]}
        self.check("Cargo.lock", lock(circle), lock(circle), [])

    def test_a_lock_that_cant_be_compared_affects_everything(self):
        good = lock(LOCK)
        for name, after in {
            "header": lock(LOCK, "version = 5\n\n"),
            "unknown section": good + '\n[[patch.unused]]\nname = "x"\nversion = "1.0.0"\n',
            "unknown field": good.replace('version = "1.0.0"\n', 'version = "1.0.0"\nnew = "x"\n', 1),
            "missing dependency": lock({**LOCK, "maths 1.0.0": ["nothing"]}),
            "ambiguous dependency": lock({**LOCK, "maths 2.0.0": []}),
            "missing plugin": lock({k: v for k, v in LOCK.items() if k != "tuner 0.1.0"}),
            "empty": "",
        }.items():
            with self.subTest(name):
                self.check("Cargo.lock", good, after, None)

    def test_a_bundle_name_affects_only_its_plugin(self):
        self.check("bundler.toml", BUNDLER, BUNDLER.replace('"Tuner"', '"OpenTuner"'), ["tuner"])
        self.check("bundler.toml", BUNDLER, BUNDLER + '[compressor]\nname = "Compressor"\n', ["compressor"])
        self.check("bundler.toml", BUNDLER, BUNDLER.replace("# Names.", "# Bundle names."), [])

    def test_a_bundler_toml_that_cant_be_compared_affects_everything(self):
        for after in [BUNDLER + '[nobody]\nname = "Nobody"\n', BUNDLER + "name = [\n", 'name = "x"\n' + BUNDLER,
                      BUNDLER + '[tuner]\nname = "Again"\n']:
            with self.subTest(after):
                self.check("bundler.toml", BUNDLER, after, None)

    def test_a_file_missing_from_either_side_affects_everything(self):
        def versions(path):
            raise ValueError(f"no {path}")
        self.assertTrue(affected(PACKAGES, ["Cargo.lock"], versions)[0])


class Named(unittest.TestCase):
    """The plugins a manual run makes installers of."""

    def setUp(self):
        packaged = patch.object(module, "packaged_here", lambda directory: directory != "plugins/open-chorus")
        packaged.start()
        self.addCleanup(packaged.stop)

    def test_a_plugin_is_named_by_its_repository_or_its_crate(self):
        self.assertEqual(named(PACKAGES, "open-compressor"), {"compressor"})
        self.assertEqual(named(PACKAGES, "compressor, open-guitar-tuner  open-compressor"), {"compressor", "tuner"})

    def test_a_name_that_isnt_a_plugin_is_refused(self):
        for text in ["open-nothing", "open-compressor open-nothing", "presets", "xtask", "--all", "", " , "]:
            with self.subTest(text), self.assertRaises(ValueError):
                named(PACKAGES, text)

    def test_a_plugin_with_no_installers_is_refused(self):
        with self.assertRaisesRegex(ValueError, "chorus"):
            named(PACKAGES, "open-compressor open-chorus")


if __name__ == "__main__":
    unittest.main()
