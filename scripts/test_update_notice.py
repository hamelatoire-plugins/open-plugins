"""Checks that every plugin with the update notice uses the shared one, and names its own release home (ADR 0017)."""

import re
import tempfile
import unittest
from pathlib import Path

from package import ROOT

PRODUCT = re.compile(r'Product \{\s*repo: "([^"]+)",\s*name: "([^"]+)",\s*version: env!\("CARGO_PKG_VERSION"\),?\s*\}')
DEPENDENCY = re.compile(r"^update_notice\b", re.M)


def problems(root):
    """What is wrong with the plugins' update notices, one line each."""
    found, names = [], {}
    for manifest in sorted((root / "plugins").glob("*/Cargo.toml")):
        folder = manifest.parent
        repo = folder.name
        sources = {p: p.read_text(encoding="utf-8") for p in sorted((folder / "src").rglob("*.rs"))}
        if any("releases/latest" in text for text in sources.values()):
            found.append(f"{repo} has an update check of its own: use crates/update-notice")
        if not DEPENDENCY.search(manifest.read_text(encoding="utf-8")):
            continue
        products = [match for text in sources.values() for match in PRODUCT.findall(text)]
        if len(products) != 1:
            found.append(f"{repo} needs one update_notice::Product, with its own CARGO_PKG_VERSION, and has {len(products)}")
            continue
        named, name = products[0]
        if named != repo:
            found.append(f"{repo} checks {named} for updates")
        if name in names:
            found.append(f"{repo} and {names[name]} both call themselves {name}")
        names[name] = repo
    return found


class UpdateNotice(unittest.TestCase):
    def test_every_update_notice_is_the_shared_one_and_checks_its_own_plugin(self):
        self.assertEqual(problems(ROOT), [])

    def plugin(self, root, repo, source):
        folder = Path(root) / "plugins" / repo
        (folder / "src").mkdir(parents=True)
        (folder / "Cargo.toml").write_text("[dependencies]\nupdate_notice = { workspace = true }\n", encoding="utf-8")
        (folder / "src/editor.rs").write_text(source, encoding="utf-8")

    def product(self, repo, name):
        return f'const PRODUCT: Product = Product {{ repo: "{repo}", name: "{name}", version: env!("CARGO_PKG_VERSION") }};\n'

    def test_a_plugin_that_checks_another_is_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.plugin(tmp, "open-a", self.product("open-a", "OpenA"))
            self.plugin(tmp, "open-b", self.product("open-a", "OpenA"))
            self.assertEqual(problems(Path(tmp)), ["open-b checks open-a for updates", "open-b and open-a both call themselves OpenA"])

    def test_a_copied_check_and_a_missing_product_are_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.plugin(tmp, "open-a", 'const URL: &str = "https://github.com/x/open-a/releases/latest/download/latest.json";\n')
            found = problems(Path(tmp))
            self.assertEqual(len(found), 2)
            self.assertIn("an update check of its own", found[0])
            self.assertIn("needs one", found[1])


if __name__ == "__main__":
    unittest.main()
