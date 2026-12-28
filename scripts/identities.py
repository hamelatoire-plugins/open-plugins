#!/usr/bin/env python3
"""Fails if two plugins share a saved identity, or one differs from the registry (ADR 0010, ADR 0015).

    scripts/identities.py             # lists what's wrong, exit 1 if anything is
    scripts/identities.py --list      # every plugin's identities, as JSON
    scripts/identities.py --record    # first adds what's new to packaging/identities.json

Reads each plugin's identities from its own source: its CLAP ID and VST3 class ID from src/,
its bundle name from the root bundler.toml, and its Audio Unit codes (type, manufacturer and
subtype), Audio Unit bundle identifiers, AppId and package names from its packaging.toml, or from
its own au/ and installer/ scripts if it has none. One that should be there and can't be found fails too, so a change in how they're
written can't turn the check off.

packaging/identities.json, the registry, records them all but the bundle names. They must equal the record, and
the record must keep what it had where this branch left origin/main. Only a plugin that was never
released may change its entry: one with no checked_release (the release its entry was compared
with) and no <repo>/vX.Y.Z tag. --record adds new identities, and updates unreleased plugins.
Runs on Python 3.10.
"""

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

from package import ROOT
from plugin_packaging import AU_MANUFACTURER, read

RECORD = "packaging/identities.json"

CLAP_ID = re.compile(r'''const\s+CLAP_ID\s*:\s*&\s*(?:'static\s+)?str\s*=\s*"([^"]+)"''')
VST3_CLASS_ID = re.compile(r'const\s+VST3_CLASS_ID\s*:\s*\[\s*u8\s*;\s*16\s*\]\s*=\s*\*b"([^"]+)"')
APP_ID = re.compile(r"^AppId=\{\{([0-9A-Fa-f-]+)\}", re.M)

# The identities in src/, and their keys in the record.
SOURCE_KINDS = {"CLAP ID": "clap_id", "VST3 class ID": "vst3_class_id"}

# In the record, with no source here to compare it with until the bundle moves in (ADR 0011).
NOT_HERE = {"open-plugins-bundle"}

# The kinds in --list, and the packaging identities each holds.
PACKAGING_KINDS = {
    "AU code": ("au_code", "auv3_code"),
    "AU bundle identifier": ("au_identifier", "auv3_identifier", "auv3_extension_identifier"),
    "installer AppId": ("windows_app_id",),
    "macOS package identifier": ("macos_package_vst3", "macos_package_clap", "macos_package_au", "macos_package_auv3"),
    "Linux package name": ("linux_package",),
    "macOS app identifier": ("macos_app_identifier",),
}


def crate_name(manifest):
    m = re.search(r'^\[package\][^\[]*?^name = "([^"]+)"', manifest.read_text(encoding="utf-8"), re.M | re.S)
    return m.group(1) if m else None


def cmake_call(text, function):
    """The quoted arguments of the first `function(...)` call in a CMakeLists.txt; none without a call."""
    m = re.search(re.escape(function) + r"\((.*?)\n\s*\)", text, re.S)
    return dict(re.findall(r'^\s*([A-Z0-9_]+)\s+"([^"]*)"', m.group(1), re.M)) if m else {}


def audio_unit(text):
    """The identities in an au/CMakeLists.txt. One that can't be read is None."""
    def code(call, *keys):
        values = [call.get(k) for k in keys]
        return " ".join(values) if all(values) else None

    wrapper = ("INSTRUMENT_TYPE", "MANUFACTURER_CODE", "SUBTYPE_CODE")
    auv2 = cmake_call(text, "target_add_auv2_wrapper")
    found = {"au_code": code(auv2, *wrapper), "au_identifier": auv2.get("BUNDLE_IDENTIFIER")}
    if "target_add_auv3" in text:
        extension = cmake_call(text, "target_add_auv3_wrapper")
        app = cmake_call(text, "target_add_auv3_standalone_wrapper")
        auv3 = code(extension, *wrapper)
        # The app finds its extension by these codes, so both calls must have the same ones.
        found["auv3_code"] = auv3 if auv3 == code(app, "AU_TYPE", "AU_MANUFACTURER", "AU_SUBTYPE") else None
        found["auv3_identifier"] = app.get("BUNDLE_IDENTIFIER")
        found["auv3_extension_identifier"] = extension.get("BUNDLE_IDENTIFIER")
    return found


def shell_value(script, pattern):
    """The one value `pattern` finds in a build.sh, with $repo filled in, or None."""
    repo = re.search(r"^repo=([\w-]+)$", script, re.M)
    values = set(re.findall(pattern, script, re.M))
    return values.pop().replace("$repo", repo.group(1)) if repo and len(values) == 1 else None


def macos_packages(script):
    """The package identifier of each format an installer/macos/build.sh installs."""
    formats = re.search(r"^for format in ([a-z0-9 ]+); do$", script, re.M)
    identifier = shell_value(script, r'^identifier\(\) \{ echo "([^"]+)"; \}$')
    if not formats or not identifier or "$1" not in identifier:
        return {"macos_package": None}
    return {f"macos_package_{f}": identifier.replace("$1", f) for f in formats.group(1).split()}


def linux_package(script):
    """The name an installer/linux/build.sh gives the .deb, .rpm and Arch packages, or None if they differ."""
    names = {shell_value(script, p) for p in (r"^Package: (.+)$", r"^Name: (.+)$", r"^pkgname=(.+)$")}
    return names.pop() if len(names) == 1 else None


def shared_packaging(values):
    """The identities the scripts in packaging/ give a plugin with these packaging.toml values (ADR 0015)."""
    found = {k: values[k] for k in ("au_identifier", "windows_app_id", "linux_package") if k in values}
    if "au_type" in values:
        found["au_code"] = f'{values["au_type"]} {AU_MANUFACTURER} {values["au_subtype"]}'
    if "auv3_subtype" in values:
        found["auv3_code"] = f'{values["au_type"]} {AU_MANUFACTURER} {values["auv3_subtype"]}'
        found["auv3_identifier"] = values["auv3_identifier"]
        # As packaging/au/CMakeLists.txt names it.
        found["auv3_extension_identifier"] = f'{values["auv3_identifier"]}.extension'
    if "macos_package" in values:
        for f in ("vst3", "clap", *(["au"] if "au_type" in values else []), *(["auv3"] if "auv3_subtype" in values and values.get("macos_auv3") != "no" else [])):
            found[f"macos_package_{f}"] = f'{values["macos_package"]}.{f}'
    return found


def own_packaging(folder, text):
    """The identities in a plugin's own au/ and installer/ scripts (ADR 0012). One that can't be read is None."""
    found = {}
    if cmake := text("au/CMakeLists.txt"):
        found.update(audio_unit(cmake))
    if (folder / "installer/windows").is_dir():
        ids = {m.upper() for iss in folder.glob("installer/windows/*.iss") for m in APP_ID.findall(iss.read_text(encoding="utf-8"))}
        found["windows_app_id"] = ids.pop() if len(ids) == 1 else None
    if script := text("installer/macos/build.sh"):
        # The script names every format, and skips an Audio Unit the plugin doesn't have.
        missing = {f"macos_package_{f}" for f in ("au", "auv3") if f"{f}_code" not in found}
        found.update({k: v for k, v in macos_packages(script).items() if k not in missing})
    if script := text("installer/linux/build.sh"):
        found["linux_package"] = linux_package(script)
    return found


def packaging(folder):
    """{key: value} of one plugin's packaging identities, and the problems reading them.

    They're in its packaging.toml if it has one, and otherwise in its own au/ and installer/.
    """
    def text(path):
        return (folder / path).read_text(encoding="utf-8") if (folder / path).is_file() else None

    problems = []
    try:
        values = read(folder)
    except ValueError as error:
        return {}, [str(error)]
    if values:
        found = shared_packaging(values)
        problems += [f"{folder.name}: {own}/ isn't used beside a packaging.toml: delete it"
                     for own in ("au", "installer/macos", "installer/windows", "installer/linux") if (folder / own).exists()]
    else:
        found = own_packaging(folder, text)
    # The desktop app's script stays with its plugin.
    if script := text("installer/app/package.sh"):
        ids = re.findall(r"<key>CFBundleIdentifier</key><string>([^<]+)</string>", script)
        found["macos_app_identifier"] = ids[0] if len(ids) == 1 else None
    # A `$` is a variable this didn't fill in.
    unread = [k for k, v in found.items() if not v or "$" in v]
    problems += [f"{folder.name}: no {k} found in au/ or installer/" for k in unread]
    return {k: v for k, v in found.items() if k not in unread}, problems


def by_kind(entry):
    """{kind: [values]} of the packaging identities in a plugin's entry."""
    return {kind: sorted({entry[k] for k in keys if k in entry}) for kind, keys in PACKAGING_KINDS.items()}


def identities(folder, bundle_names):
    """For one plugin folder: {kind: [values]}, its entry for the record, and the problems reading them."""
    found, problems = {}, []
    sources = "\n".join(p.read_text(encoding="utf-8") for p in sorted((folder / "src").rglob("*.rs")))
    for kind, pattern in (("CLAP ID", CLAP_ID), ("VST3 class ID", VST3_CLASS_ID)):
        values = sorted(set(pattern.findall(sources)))
        if not values:
            problems.append(f"{folder.name}: no {kind} found in src/")
        elif len(values) > 1:
            problems.append(f"{folder.name}: more than one {kind} in src/: {', '.join(values)}")
        found[kind] = values
    packaged, unread = packaging(folder)
    found.update(by_kind(packaged))
    packaged = {**{key: found[kind][0] for kind, key in SOURCE_KINDS.items() if found[kind]}, **packaged}
    crate = crate_name(folder / "Cargo.toml")
    found["bundle name"] = [bundle_names.get(crate, crate)] if crate else []
    return found, packaged, problems + unread


def collect(root=ROOT):
    """For every plugin under plugins/: {repo: {kind: [values]}}, {repo: its entry for the record}, and the problems."""
    text = (root / "bundler.toml").read_text(encoding="utf-8")
    bundle_names = dict(re.findall(r'^\[([^\]]+)\]\s*\nname = "([^"]+)"', text, re.M))
    plugins, packaged, problems = {}, {}, []
    for manifest in sorted((root / "plugins").glob("*/Cargo.toml")):
        repo = manifest.parent.name
        plugins[repo], entry, found = identities(manifest.parent, bundle_names)
        if entry:
            packaged[repo] = entry
        problems += found
    return plugins, packaged, problems


def clashes(plugins):
    """[(kind, value, [repos])] for each identity two or more plugins share."""
    owners = {}
    for repo, found in plugins.items():
        for kind, values in found.items():
            for value in values:
                owners.setdefault((kind, value), []).append(repo)
    return [(kind, value, repos) for (kind, value), repos in sorted(owners.items()) if len(repos) > 1]


def git(root, *args):
    return subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True, encoding="utf-8").stdout


def record_on_main(root=ROOT):
    """The record where this branch left origin/main, empty if there was none yet."""
    base = git(root, "merge-base", "origin/main", "HEAD").strip()
    return json.loads(git(root, "show", f"{base}:{RECORD}")) if git(root, "ls-tree", base, "--", RECORD) else {}


def released(root, *records):
    """The plugins users have: those with a checked_release in a record, or a release tag here."""
    tagged = {tag.split("/")[0] for tag in git(root, "tag", "--list", "*/v*").split()}
    return tagged | {repo for record in records for repo, entry in record.items() if "checked_release" in entry}


def updated(record, packaged, frozen):
    """The record with what's new in `packaged`. The plugins in `frozen` only gain identities."""
    kept = {repo: entry for repo, entry in record.items() if repo in frozen}
    return dict(sorted({**kept, **{repo: {**entry, **kept.get(repo, {})} for repo, entry in packaged.items()}}.items()))


def differences(packaged, record):
    """What differs between the plugins' identities and the record, as messages."""
    problems = []
    for repo in sorted((packaged.keys() | record.keys()) - NOT_HERE):
        now, recorded = packaged.get(repo, {}), record.get(repo, {})
        for key in sorted((now.keys() | recorded.keys()) - {"checked_release"}):
            if key not in recorded:
                problems.append(f"{repo}: {key} {now[key]} isn't in {RECORD}: run scripts/identities.py --record")
            elif key not in now:
                problems.append(f"{repo}: {key} is missing, and was {recorded[key]}")
            elif now[key] != recorded[key]:
                problems.append(f"{repo}: {key} changed from {recorded[key]} to {now[key]}")
    return problems


def rewritten(before, record, frozen):
    """What the record had on main for the plugins in `frozen` and has changed or lost, as messages."""
    return [f"{repo}: {RECORD} has {record.get(repo, {}).get(key, 'nothing')} for {key}, and {value} on main. "
            "A released identity never changes"
            for repo, entry in sorted(before.items()) if repo in frozen
            for key, value in entry.items() if record.get(repo, {}).get(key) != value]


def main(argv=None, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--list", action="store_true", help="print every plugin's identities as JSON")
    parser.add_argument("--record", action="store_true", help=f"add what's new to {RECORD} first")
    args = parser.parse_args(argv)
    plugins, packaged, problems = collect(root)
    path = root / RECORD
    record = json.loads(path.read_text(encoding="utf-8")) if path.is_file() else {}
    try:
        before = record_on_main(root)
        frozen = released(root, before, record)
    except subprocess.CalledProcessError as error:
        print(f"::error::Can't compare {RECORD} with origin/main: {error.stderr.strip()}")
        return 1
    if args.record:
        record = updated(record, packaged, frozen)
        path.parent.mkdir(exist_ok=True)
        path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    problems += differences(packaged, record) + rewritten(before, record, frozen)
    if args.list:
        print(json.dumps(plugins, indent=2))
    elsewhere = {repo: by_kind(record[repo]) for repo in NOT_HERE & record.keys()}
    for kind, value, repos in clashes({**plugins, **elsewhere}):
        problems.append(f"{' and '.join(repos)} share the {kind} {value}")
    for problem in problems:
        print(f"::error::{problem}")
    if not problems and not args.list:
        packages = sum(1 for entry in packaged.values() if entry.keys() - SOURCE_KINDS.values())
        print(f"{len(plugins)} plugins, no shared identities. {packages} are packaged, all as recorded.")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
