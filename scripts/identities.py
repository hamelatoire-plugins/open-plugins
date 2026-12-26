#!/usr/bin/env python3
"""Fails if two plugins here share an identity a host, macOS or Windows saves (ADR 0010).

    scripts/identities.py           # lists the clashes, exit 1 if there are any
    scripts/identities.py --list    # every plugin's identities, as JSON

Reads each plugin's identities from its own source: its CLAP ID and VST3 class ID from src/,
its Audio Unit codes (type, manufacturer and subtype) and bundle identifiers, AUv2 and AUv3, from
au/CMakeLists.txt, its installer AppId from installer/windows/*.iss, and its bundle name from the root
bundler.toml. A plugin whose CLAP ID, VST3 class ID or Audio Unit bundle identifier can't be found
fails too, so a change in how they're written can't turn the check off. Runs on Python 3.10.
"""

import argparse
import json
import re
import sys
from pathlib import Path

from package import ROOT
from plugin_root import wrapper_codes

CLAP_ID = re.compile(r'''const\s+CLAP_ID\s*:\s*&\s*(?:'static\s+)?str\s*=\s*"([^"]+)"''')
VST3_CLASS_ID = re.compile(r'const\s+VST3_CLASS_ID\s*:\s*\[\s*u8\s*;\s*16\s*\]\s*=\s*\*b"([^"]+)"')
AU_IDENTIFIER = re.compile(r'^\s*BUNDLE_IDENTIFIER\s+"([^"]+)"', re.M)
APP_ID = re.compile(r"^AppId=\{\{([0-9A-Fa-f-]+)\}", re.M)


def crate_name(manifest):
    m = re.search(r'^\[package\][^\[]*?^name = "([^"]+)"', manifest.read_text(encoding="utf-8"), re.M | re.S)
    return m.group(1) if m else None


def identities(folder, bundle_names):
    """{kind: [values]} for one plugin folder, and the problems reading it."""
    found, problems = {}, []
    sources = "\n".join(p.read_text(encoding="utf-8") for p in sorted((folder / "src").rglob("*.rs")))
    for kind, pattern in (("CLAP ID", CLAP_ID), ("VST3 class ID", VST3_CLASS_ID)):
        values = sorted(set(pattern.findall(sources)))
        if not values:
            problems.append(f"{folder.name}: no {kind} found in src/")
        found[kind] = values
    cmake = folder / "au/CMakeLists.txt"
    if cmake.is_file():
        text = cmake.read_text(encoding="utf-8")
        codes = [wrapper_codes(text, f) for f in ("target_add_auv2_wrapper", "target_add_auv3_wrapper")]
        found["AU code"] = sorted({f'{c["type"]} {c["manufacturer"]} {c["subtype"]}' for c in codes if c})
        found["AU bundle identifier"] = sorted(set(AU_IDENTIFIER.findall(text)))
        if not found["AU bundle identifier"]:
            problems.append(f"{folder.name}: no AU bundle identifier found in au/CMakeLists.txt")
    found["installer AppId"] = sorted({m.upper() for iss in sorted(folder.glob("installer/windows/*.iss"))
                                       for m in APP_ID.findall(iss.read_text(encoding="utf-8"))})
    crate = crate_name(folder / "Cargo.toml")
    found["bundle name"] = [bundle_names.get(crate, crate)] if crate else []
    return found, problems


def collect(root=ROOT):
    """{repo: {kind: [values]}} for every plugin under plugins/, and the problems reading them."""
    text = (root / "bundler.toml").read_text(encoding="utf-8")
    bundle_names = dict(re.findall(r'^\[([^\]]+)\]\s*\nname = "([^"]+)"', text, re.M))
    plugins, problems = {}, []
    for manifest in sorted((root / "plugins").glob("*/Cargo.toml")):
        plugins[manifest.parent.name], found = identities(manifest.parent, bundle_names)
        problems += found
    return plugins, problems


def clashes(plugins):
    """[(kind, value, [repos])] for each identity two or more plugins share."""
    owners = {}
    for repo, found in plugins.items():
        for kind, values in found.items():
            for value in values:
                owners.setdefault((kind, value), []).append(repo)
    return [(kind, value, repos) for (kind, value), repos in sorted(owners.items()) if len(repos) > 1]


def main(argv=None, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--list", action="store_true", help="print every plugin's identities as JSON")
    args = parser.parse_args(argv)
    plugins, problems = collect(root)
    if args.list:
        print(json.dumps(plugins, indent=2))
    found = clashes(plugins)
    for kind, value, repos in found:
        problems.append(f"{' and '.join(repos)} share the {kind} {value}")
    for problem in problems:
        print(f"::error::{problem}")
    if not problems and not args.list:
        print(f"{len(plugins)} plugins, no shared identities.")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
