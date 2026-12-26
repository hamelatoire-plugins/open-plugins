#!/usr/bin/env python3
"""Makes each plugin's release zips and latest.json from the build artifacts (ADR 0007).

    scripts/package.py --artifacts artifacts --out release --plugins "-p tilt_eq" [--releases JSON] [--all-platforms]

For every plugin and platform it writes release/<repo>/<repo>-plugins-<platform>.zip holding
exactly one <Name>.vst3 and one <Name>.clap at the top, the layout the bundle reads (Open Plugins
Bundle ADR 0007, 0009, 0010). The macOS zip also holds the plugin's Audio Units, when it has them,
as the plugins' own releases did. Its installers and Linux packages, which
scripts/plugin_installers.py wrote to the open-installers-* artifacts, are copied next to the zips
(ADR 0012). A released plugin also gets latest.json, pointing at its release in its own
repository, which the update check reads (Open Bass Pedalboard ADR 0051). With --all-platforms, a
missing platform is an error, as it must be for a release. Runs on Python 3.10.
"""

import argparse
import json
import re
import shutil
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PLATFORMS = ["windows", "linux", "linux-arm64", "macos-universal"]
ORG = "hamelatoire-plugins"


def crates_to_repos():
    """{crate name: repository} from plugins/*/Cargo.toml."""
    result = {}
    for manifest in sorted((ROOT / "plugins").glob("*/Cargo.toml")):
        m = re.search(r'^\[package\][^\[]*?^name = "([^"]+)"', manifest.read_text(encoding="utf-8"), re.M | re.S)
        if m:
            result[m.group(1)] = manifest.parent.name
    return result


def crate_version(folder):
    """The version in a plugin's Cargo.toml."""
    return re.search(r'^\[package\][^\[]*?^version = "([^"]+)"', (folder / "Cargo.toml").read_text(encoding="utf-8"), re.M | re.S)[1]


def bundle_names():
    """{crate name: bundle name} from the root bundler.toml."""
    text = (ROOT / "bundler.toml").read_text(encoding="utf-8")
    return dict(re.findall(r'^\[([^\]]+)\]\s*\nname = "([^"]+)"', text, re.M))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--artifacts", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--plugins", default="", help='the crates, as "-p a -p b"')
    parser.add_argument("--releases", default="[]", help="the release plan's JSON")
    parser.add_argument("--all-platforms", action="store_true")
    args = parser.parse_args(argv)

    crates = [c for c in args.plugins.split() if c != "-p"]
    releases = {r["crate"]: r for r in json.loads(args.releases)}
    crates += [c for c in releases if c not in crates]
    repos, names = crates_to_repos(), bundle_names()
    errors = []

    for crate in crates:
        repo, name = repos.get(crate), names.get(crate)
        if not repo:
            errors.append(f"{crate}: no plugins/<repo>/Cargo.toml")
            continue
        if not name:
            # cargo xtask bundle names a plugin with no bundler.toml entry after its crate.
            name = crate
            print(f"::warning::{repo}: no bundler.toml entry for {crate}, so its bundles are named {crate}")
        out = args.out / repo
        out.mkdir(parents=True, exist_ok=True)
        for platform in PLATFORMS:
            bundled = args.artifacts / f"open-plugins-{platform}"
            parts = [f"{name}.vst3", f"{name}.clap"]
            if not bundled.is_dir():
                if args.all_platforms or crate in releases:
                    errors.append(f"{repo}: no {platform} build")
                continue
            missing = [p for p in parts if not (bundled / p).exists()]
            if missing:
                errors.append(f"{repo}: {platform} build has no {', '.join(missing)}")
                continue
            if platform == "macos-universal":
                parts += [p for p in (f"{name}.component", f"{name} AUv3.app") if (bundled / p).exists()]
            stage = args.out / ".stage" / repo / platform
            stage.mkdir(parents=True)
            for part in parts:
                (shutil.copytree if (bundled / part).is_dir() else shutil.copy2)(bundled / part, stage / part)
            zip_path = (out / f"{repo}-plugins-{platform}.zip").resolve()
            subprocess.run(["zip", "-qry", str(zip_path), *parts], cwd=stage, check=True)
            print(f"{repo}: {zip_path.name}")
        for installer in sorted(args.artifacts.glob(f"open-installers-*/{repo}/*")):
            shutil.copy2(installer, out / installer.name)
            print(f"{repo}: {installer.name}")
        if crate in releases:
            version = releases[crate]["version"]
            (out / "latest.json").write_text(json.dumps({
                "version": version,
                "tag": f"v{version}",
                "url": f"https://github.com/{ORG}/{repo}/releases/tag/v{version}",
                "published": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            }) + "\n", encoding="utf-8")
            print(f"{repo}: latest.json for v{version}")

    shutil.rmtree(args.out / ".stage", ignore_errors=True)
    for error in errors:
        print(f"::error::{error}")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
