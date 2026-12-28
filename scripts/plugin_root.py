#!/usr/bin/env python3
"""Says what packages a plugin has, and gives the scripts in packaging/ a clean folder to build them in.

    scripts/plugin_root.py open-lofi              # after cargo xtask bundle
    scripts/plugin_root.py open-lofi --describe   # what it has, as JSON

scripts/plugin_installers.py uses both (ADR 0015). The folder is plugins/<repo>/target, ignored by
git, with copies of the plugin's .vst3 and .clap from the workspace's bundled folder in bundled/.
It starts empty every time: the Audio Unit is built there, and clap-wrapper's Makefile build loses
the AU's Info.plist entry when it reconfigures a build folder it has already built in. Accepts a
repository (open-lofi) or a crate (lofi). Runs on Python 3.10.
"""

import argparse
import json
import os
import shutil
import sys
from pathlib import Path

from package import ROOT, bundle_names, crates_to_repos
from plugin_packaging import AU_MANUFACTURER, read


def find(plugin):
    """(repo, crate, bundle name) for a repository or crate name."""
    repos = crates_to_repos()
    crate = plugin if plugin in repos else next((c for c, r in repos.items() if r == plugin), None)
    if crate is None:
        raise SystemExit(f"No plugin {plugin} under plugins/")
    return repos[crate], crate, bundle_names().get(crate, crate)


def describe(plugin, root=ROOT):
    """What the scripts in packaging/ can build for the plugin, from its packaging.toml, as a dict."""
    repo, crate, name = find(plugin)
    folder = root / "plugins" / repo
    values = read(folder) or {}
    codes = lambda key: {"type": values["au_type"], "manufacturer": AU_MANUFACTURER, "subtype": values[key]} if key in values else None
    return {
        "repo": repo,
        "crate": crate,
        "name": name,
        "packaging": values,
        "au": codes("au_subtype"),
        "auv3": codes("auv3_subtype"),
        # A desktop app's script stays with its plugin.
        "app": (folder / "installer/app/package.sh").is_file(),
        "macos_installer": "macos_package" in values,
        "windows_installer": "windows_app_id" in values,
        "linux_packages": "linux_package" in values,
    }


def prepare(plugin, bundled, root=ROOT):
    """Empties plugins/<repo>/target and copies the plugin's bundles to its bundled/. Returns the plugin's folder."""
    repo, crate, name = find(plugin)
    folder = root / "plugins" / repo
    # A fresh target/ every time: see the module's doc on the Audio Unit's build folder.
    target = folder / "target"
    if target.is_symlink():
        target.unlink()
    shutil.rmtree(target, ignore_errors=True)
    out = target / "bundled"
    out.mkdir(parents=True)
    for part in (f"{name}.vst3", f"{name}.clap", f"{name}.aaxplugin"):
        source = Path(bundled) / part
        if part.endswith(".aaxplugin") and not source.exists():
            continue  # Only a signed one, which CI doesn't build, goes in the Windows installer.
        if not source.exists():
            raise SystemExit(f"{source} is missing: run cargo xtask bundle -p {crate} --release first")
        if source.is_dir():
            shutil.copytree(source, out / part, symlinks=True)
        else:
            shutil.copy2(source, out / part)
    return folder


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("plugin", help="a repository (open-lofi) or crate (lofi)")
    parser.add_argument("--describe", action="store_true", help="print what it has as JSON, and change nothing")
    parser.add_argument("--bundled", type=Path, help="the workspace's bundled folder (default: target/bundled)")
    args = parser.parse_args(argv)
    if args.describe:
        print(json.dumps(describe(args.plugin), indent=2))
        return 0
    target_dir = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target"))
    folder = prepare(args.plugin, args.bundled or target_dir / "bundled")
    print(folder)
    return 0


if __name__ == "__main__":
    sys.exit(main())
