#!/usr/bin/env python3
"""Which plugins and shared crates a change affects (ADR 0009).

A package is affected when a changed file is in its directory, or when it depends, through a
path dependency, on an affected package. A crate inside a plugin's directory, such as
open-guitar-tuner's desktop app, counts as its plugin. A change to Cargo.lock affects the packages whose
dependencies it changed, direct or not, and one to bundler.toml the plugins whose entries it
changed; if either can't be compared, it affects everything. One to the shared packaging scripts
affects the plugins that use them, those with a packaging.toml (ADR 0015). Any other change outside every
package (the root Cargo.toml, xtask/, the build workflow, this script) affects everything. A
change only to documentation, a website or a script no build runs affects nothing.
Runs on Python 3.10, so without tomllib.

    scripts/affected.py --base <rev>        # files changed between <rev> and HEAD
    scripts/affected.py --all               # everything (the weekly run, the build:all label)
    scripts/affected.py --plugins "open-limiter open-gate"   # those plugins, for installers to try

Prints a JSON summary, and with --github-output writes the step outputs `any`, `plugins`,
`test_args` (`-p a -p b`, for `cargo test` and `cargo xtask bundle`) and `mac`: whether a pull
request with this change builds macOS, and bundles and packages at all, which most don't.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parent.parent

# Files that change nothing a build or a test can see.
IGNORED = [
    re.compile(r"(^|/)[^/]+\.md$"),
    re.compile(r"^docs/"),
    re.compile(r"^\.claude/"),
    # The bundle holds no Rust: it packs the plugins' published releases (ADR 0011).
    re.compile(r"^bundle/"),
    re.compile(r"^plugins/[^/]+/(docs|site)/"),
    # The hub's page, and the look of the websites.
    re.compile(r"^(hub|website)/"),
    re.compile(r"^\.github/workflows/(pages|auto-author-assign|bundle|hub-cards|labels|lint|updates)\.yml$"),
    # Signing, which only a release does (ADR 0025).
    re.compile(r"^\.github/actions/sign-windows/"),
    # The linters' settings and lists: lint.yml runs in full on every change.
    re.compile(r"^\.github/actionlint\.yaml$"),
    re.compile(r"^scripts/(adr_)?lint\.py$"),
    # Scripts no build job runs: the scripts' tests, which the Affected job runs on every change,
    # and those for moves, websites, release homes, pull requests' labels, the update files, the hub's cards, the bundle and the release job. A script not listed affects everything.
    re.compile(r"^scripts/test_[^/]+\.py$"),
    re.compile(r"^scripts/(bundle_release|check_assets|hub_cards|hub_site|identities|patch_notes|pr_labels|publish_release|publish_site|release_plan|retire_home|update_files|wire_manifest)\.py$"),
    re.compile(r"^scripts/move-plugin\.sh$"),
    # The record of the packaging identities: only scripts/identities.py reads it.
    re.compile(r"^packaging/identities\.json$"),
    re.compile(r"^(COPYING|\.gitignore|rustfmt\.toml)$"),
    re.compile(r"(^|/)\.gitkeep$"),
]

# What only a Mac can check: the Audio Units, the macOS packages and the desktop app, and the build
# itself. A pull request that changes one of these builds and packages Linux, ARM64 and macOS; any
# other only runs the tests on Linux and leaves the builds to the nightly run.
NEEDS_MAC = [
    re.compile(r"^plugins/[^/]+/installer/app/"),
    re.compile(r"^plugins/[^/]+/packaging\.toml$"),
    re.compile(r"^(packaging|scripts|xtask)/"),
    re.compile(r"^\.github/workflows/build\.yml$"),
]


# One [[package]] of a Cargo.lock, as Cargo writes it.
LOCK_PACKAGE = re.compile(
    r'name = "(?P<name>[^"]+)"\nversion = "(?P<version>[^"]+)"'
    r'(?:\nsource = "(?P<source>[^"]+)")?(?:\nchecksum = "(?P<checksum>[^"]+)")?'
    r'(?:\ndependencies = \[\n(?P<dependencies>(?: "[^"]+",\n)*)\])?')


def packages_from_metadata(metadata):
    """The workspace's packages as {name: (directory relative to the root, [path dependencies])}."""
    root = PurePosixPath(metadata["workspace_root"].replace("\\", "/"))
    members = set(metadata["workspace_members"])
    packages = {}
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        directory = PurePosixPath(package["manifest_path"].replace("\\", "/")).parent.relative_to(root)
        deps = [d["name"] for d in package["dependencies"] if d.get("path")]
        packages[package["name"]] = (str(directory), deps)
    return packages


def dev_only(metadata):
    """{package: the dependencies only its tests use}, for affected()'s `ignored`: nothing of them ships."""
    result = {}
    for package in metadata["packages"]:
        kinds = {}
        for d in package["dependencies"]:
            kinds.setdefault(d["name"], set()).add(d.get("kind"))
        result[package["name"]] = {name for name, used in kinds.items() if used == {"dev"}}
    return result


def parse_lock(text):
    """A Cargo.lock as (its header, {(name, version, source): (checksum, [dependencies])}).

    Raises ValueError on anything it doesn't know, such as a [[patch.unused]] section.
    """
    header, *blocks = text.replace("\r\n", "\n").split("[[package]]\n")
    packages = {}
    for block in blocks:
        m = LOCK_PACKAGE.fullmatch(block.strip())
        if not m:
            raise ValueError(f"unknown Cargo.lock entry: {block.strip()[:80]!r}")
        key = (m["name"], m["version"], m["source"])
        if key in packages:
            raise ValueError(f"{m['name']} {m['version']} is in Cargo.lock twice")
        packages[key] = (m["checksum"], re.findall(r'"([^"]+)"', m["dependencies"] or ""))
    return header, packages


def dependency_sets(lock, names, ignored):
    """{workspace package: everything it depends on in `lock`, itself included}, for those of `names` in it.

    Leaves out the dependencies in `ignored`, {workspace package: names}: Cargo.lock doesn't say
    which are only for tests.
    """
    by_name = {}
    for key in lock:
        by_name.setdefault(key[0], []).append(key)

    def resolve(dependency):
        # "name", "name version" or "name version (source)": as much as it takes to be unique. So
        # the text changes when an unrelated package brings a second version; the package doesn't.
        name, version, source = (dependency.split(" ", 2) + [None, None])[:3]
        found = [k for k in by_name.get(name, []) if version in (None, k[1])
                 and (source is None or source == f"({k[2]})")]
        if len(found) != 1:
            raise ValueError(f"{dependency!r} matches {len(found)} packages in Cargo.lock")
        return found[0]

    edges = {key: frozenset(map(resolve, dependencies)) for key, (_, dependencies) in lock.items()}
    for key in edges:
        if key[2] is None and (skipped := ignored.get(key[0])):
            edges[key] = frozenset(d for d in edges[key] if d[0] not in skipped)
    sets = {}
    for name in names:
        own = [k for k in by_name.get(name, []) if k[2] is None]
        if not own:
            continue
        seen, waiting = set(own), list(own)
        while waiting:
            new = edges[waiting.pop()] - seen
            seen |= new
            waiting += new
        sets[name] = {(key, lock[key][0], edges[key]) for key in seen}
    return sets


def lock_changes(packages, before, after, ignored):
    """The packages whose dependencies differ between two Cargo.locks. Raises ValueError if it can't tell."""
    (old_header, old), (new_header, new) = parse_lock(before), parse_lock(after)
    if old_header != new_header:
        raise ValueError("Cargo.lock's header changed")
    old_sets, new_sets = dependency_sets(old, packages, ignored), dependency_sets(new, packages, ignored)
    if missing := set(packages) - set(new_sets):
        raise ValueError(f"not in Cargo.lock: {', '.join(sorted(missing))}")
    return {name for name in packages if old_sets.get(name) != new_sets[name]}


def parse_bundler(text):
    """bundler.toml as {crate name: its settings}. Raises ValueError on anything but [crate] sections."""
    entries, current = {}, None
    for line in text.splitlines():
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if m := re.fullmatch(r"\[([\w-]+)\]", line):
            current = m[1]
            if current in entries:
                raise ValueError(f"[{current}] is in bundler.toml twice")
            entries[current] = []
        elif current is not None and re.fullmatch(r'\w+ = "[^"]*"', line):
            entries[current].append(line)
        else:
            raise ValueError(f"unknown line in bundler.toml: {line!r}")
    return entries


def bundler_changes(packages, before, after, _ignored):
    """The packages whose bundler.toml entries differ. Raises ValueError if it can't tell."""
    old, new = parse_bundler(before), parse_bundler(after)
    names = {name for name in old.keys() | new.keys() if old.get(name) != new.get(name)}
    if unknown := names - set(packages):
        raise ValueError(f"no such package: {', '.join(sorted(unknown))}")
    return names


# The files outside every package that are compared entry by entry.
COMPARED = {"Cargo.lock": lock_changes, "bundler.toml": bundler_changes}


def versions_since(base):
    """A function giving a file's text at `base` and at HEAD, for affected(). It raises ValueError if either is missing."""
    def versions(path):
        texts = []
        for revision in (base, "HEAD"):
            shown = subprocess.run(["git", "show", f"{revision}:{path}"], capture_output=True, encoding="utf-8")
            if shown.returncode:
                raise ValueError(f"no {path} at {revision}")
            texts.append(shown.stdout)
        return texts
    return versions


def packaged_here(directory):
    """Whether the plugin in `directory` is packaged by the shared scripts in packaging/ (ADR 0015)."""
    return (ROOT / directory / "packaging.toml").is_file()


def owners(packages, changed, versions, ignored):
    """Returns (everything, set of packages a changed path belongs to or changes the entries of)."""
    direct = set()
    for path in changed:
        if any(p.search(path) for p in IGNORED):
            continue
        if path in COMPARED and versions:
            try:
                names = COMPARED[path](packages, *versions(path), ignored)
            except ValueError as error:
                print(f"{path} affects everything: {error}", file=sys.stderr)
                return True, set(packages)
            # xtask builds every bundle, so a change to what it depends on affects them all.
            if any(not packages[n][0].startswith(("plugins/", "crates/")) for n in names):
                return True, set(packages)
            direct |= names
            continue
        if path.startswith("packaging/"):
            direct |= {name for name, (directory, _) in packages.items() if packaged_here(directory)}
            continue
        owner = None
        for name, (directory, _) in packages.items():
            # Only plugins and shared crates own their files: xtask/ is the build, like Cargo.lock.
            if not directory.startswith(("plugins/", "crates/")):
                continue
            if path == directory or path.startswith(directory + "/"):
                # The deepest directory wins, should one package ever sit inside another.
                if owner is None or len(directory) > len(packages[owner][0]):
                    owner = name
        if owner is None:
            return True, set(packages)
        direct.add(owner)
    return False, direct


def dependents(packages, names, ignored):
    """The packages that depend, through path dependencies not in `ignored`, on any of `names`, and `names`."""
    result = set(names)
    grew = True
    while grew:
        grew = False
        for name, (_, deps) in packages.items():
            if name not in result and any(d in result and d not in ignored.get(name, ()) for d in deps):
                result.add(name)
                grew = True
    return result


def fold(packages, names):
    """`names` with each crate inside a plugin's directory, such as a desktop app, replaced by its plugin."""
    plugins = {directory: name for name, (directory, _) in packages.items()}
    # plugins/<repo>/<app> belongs to the crate at plugins/<repo>.
    return {plugins["/".join(d.split("/")[:2])] if (d := packages[n][0]).startswith("plugins/") else n for n in names}


def affected(packages, changed, versions=None, ignored=None):
    """Returns (everything, set of affected package names) for a list of changed paths.

    `versions` gives a path's text before and after (versions_since); without it, a change to
    Cargo.lock or bundler.toml affects everything. `ignored`, {package: names}, are dependencies
    not to follow: a release passes dev_only(). CI passes none, so it tests all a change can break.
    """
    ignored = ignored or {}
    everything, direct = owners(packages, changed, versions, ignored)
    return everything, fold(packages, set(packages) if everything else dependents(packages, direct, ignored))


def needs_mac(changed):
    """Whether a pull request that changes these paths builds macOS."""
    return any(any(p.search(path) for p in NEEDS_MAC) and not any(p.search(path) for p in IGNORED)
               for path in changed)


def named(packages, text):
    """The packages of the plugins named in `text`, by repository or crate, to make installers of.

    Raises ValueError for a name that isn't a plugin, or a plugin that has no installers.
    """
    plugins = {}
    for name, (directory, _) in packages.items():
        if directory.startswith("plugins/") and directory.count("/") == 1:
            plugins[name] = plugins[directory.split("/")[1]] = name
    words = text.replace(",", " ").split()
    if not words:
        raise ValueError("no plugin named")
    if unknown := [w for w in words if w not in plugins]:
        raise ValueError(f"no such plugin: {', '.join(unknown)}")
    names = {plugins[w] for w in words}
    if without := sorted(n for n in names if not packaged_here(packages[n][0])):
        raise ValueError(f"no packaging.toml, so no installers: {', '.join(without)}")
    return names


def split(packages, names):
    plugins = sorted(n for n in names if packages[n][0].startswith("plugins/"))
    crates = sorted(n for n in names if packages[n][0].startswith("crates/"))
    return plugins, crates


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--base", help="the revision to compare HEAD with")
    group.add_argument("--all", action="store_true", help="treat every package as affected")
    group.add_argument("--plugins", help="only these plugins, by repository or crate")
    parser.add_argument("--github-output", action="store_true", help="write the step outputs to $GITHUB_OUTPUT")
    args = parser.parse_args(argv)

    metadata = json.loads(subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        check=True, capture_output=True, text=True).stdout)
    packages = packages_from_metadata(metadata)

    if args.all:
        everything, names = True, fold(packages, set(packages))
        changed = []
    elif args.plugins is not None:
        try:
            everything, names, changed = False, named(packages, args.plugins), []
        except ValueError as error:
            sys.exit(f"::error::{error}")
    else:
        changed = subprocess.run(["git", "diff", "--name-only", args.base, "HEAD"],
                                 check=True, capture_output=True, text=True).stdout.split()
        everything, names = affected(packages, changed, versions_since(args.base))

    plugins, crates = split(packages, names)
    tested = plugins + crates
    mac = args.all or needs_mac(changed)
    summary = {"everything": everything, "mac": mac, "changed": changed, "plugins": plugins, "crates": crates}
    print(json.dumps(summary, indent=2))

    if args.github_output:
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
            out.write(f"any={'true' if tested else 'false'}\n")
            out.write(f"plugins={' '.join('-p ' + p for p in plugins)}\n")
            out.write(f"test_args={' '.join('-p ' + p for p in tested)}\n")
            out.write(f"mac={'true' if mac else 'false'}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
