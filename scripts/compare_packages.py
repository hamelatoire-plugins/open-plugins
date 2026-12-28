#!/usr/bin/env python3
"""Fails if a plugin's packages differ from the ones another version of the scripts built (ADR 0015).

    scripts/compare_packages.py plan --base <rev>        # which plugins switched to packaging/, and what to try
    scripts/compare_packages.py compare <old> <new>      # two folders of packages, <folder>/<repo>/...
    scripts/compare_packages.py bundled <old> <new>      # two bundled folders: the Audio Units
    scripts/compare_packages.py installed <old> <new>    # Windows: what each installer leaves; CI only
    scripts/compare_packages.py update <published> <new> # installs both in turn; CI only

compare-packages.yml builds both from the same VST3 and CLAP, so nearly everything must be equal:
names, identifiers, versions, scripts, settings, and each file's path, mode and contents, the Audio
Units' executables included. Only times, the build folder and what sums them up are left out.

compare reads each kind of package where its tools are: .pkg on macOS, .exe anywhere, .deb, .rpm
and Arch in their distribution. A Windows installer's header is its compiled script, so equal
headers mean equal scripts. Runs on Python 3.10.
"""

import argparse
import hashlib
import json
import lzma
import os
import plistlib
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ORG = "hamelatoire-plugins"


def output(*command, **kwargs):
    return subprocess.run([str(c) for c in command], check=True, stdout=subprocess.PIPE, encoding="utf-8", **kwargs).stdout


# Reading each kind of package into {what: value}, to compare.

def files(folder):
    """{path: its mode and contents} of everything in a folder."""
    found = {}
    for path in sorted(folder.rglob("*")):
        name = path.relative_to(folder).as_posix()
        mode = oct(path.lstat().st_mode)
        if path.is_symlink():
            found[name] = (mode, os.readlink(path))
        elif path.is_dir():
            found[name] = (mode, "folder")
        elif path.name == "Info.plist":
            found[name] = (mode, plistlib.loads(path.read_bytes()))
        else:
            found[name] = (mode, hashlib.sha256(path.read_bytes()).hexdigest())
    return found


def signature(bundle):
    """A bundle's entitlements, and whether it's only ad-hoc signed. It must be valid."""
    subprocess.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    shown = subprocess.run(["codesign", "--display", "--verbose=2", "--entitlements", "-", "--xml", bundle],
                           check=True, capture_output=True)
    details = shown.stderr.decode()
    return {"entitlements": shown.stdout.decode(),
            "identifier": re.findall(r"^Identifier=(.*)$", details, re.M),
            "signature": re.findall(r"^Signature=(.*)$", details, re.M),
            "team": re.findall(r"^TeamIdentifier=(.*)$", details, re.M)}


def without_code_hashes(resources):
    """A CodeResources without the hashes of the signed code inside the bundle."""
    return {key: {name: {k: v for k, v in entry.items() if k not in ("cdhash", "requirement")} if isinstance(entry, dict) else entry
                  for name, entry in value.items()} if key in ("files", "files2") else value
            for key, value in resources.items()}


def unsigned_code(path):
    """An executable's contents without its signature."""
    with tempfile.TemporaryDirectory() as work:
        copy = shutil.copy2(path, Path(work) / "code")
        subprocess.run(["codesign", "--remove-signature", copy], check=True, capture_output=True)
        return hashlib.sha256(Path(copy).read_bytes()).hexdigest()


def mac_files(folder):
    """files() of a folder of macOS bundles, with an AUv3's app and extension read in two parts.

    Their signature holds the entitlements file as written, comments included, and each plugin's own
    copy had other comments. So their code is compared without the signature, and what the signature
    says (the entitlements too) on its own. Everything else is compared as it is.
    """
    found = files(folder)
    for app in sorted([p for p in [folder, *folder.rglob("*.app")] if p.name.endswith(" AUv3.app")]):
        for bundle in [app, *sorted(app.glob("Contents/PlugIns/*.appex"))]:
            name = lambda path: path.relative_to(folder).as_posix()
            resources = bundle / "Contents/_CodeSignature/CodeResources"
            for code in (bundle / "Contents/MacOS").iterdir():
                found[name(code)] = (found[name(code)][0], unsigned_code(code))
            found[name(resources)] = (found[name(resources)][0], without_code_hashes(plistlib.loads(resources.read_bytes())))
            found[f"{bundle.name}: signature"] = signature(bundle)
    return found


def bundles(folder):
    """The Audio Units in a bundled folder."""
    found = {}
    for path in sorted([*folder.glob("*.component"), *folder.glob("* AUv3.app")]):
        found |= {f"{path.name}/{k}": v for k, v in mac_files(path).items()}
        found[f"{path.name}: signature"] = signature(path)
    return found


def xml(path):
    """An XML file as [(tag, attributes, text)], without comments."""
    return [(e.tag, sorted(e.attrib.items()), (e.text or "").strip()) for e in ET.parse(path).iter()]


def macos_pkg(path, work):
    expanded = work / "pkg"
    subprocess.run(["pkgutil", "--expand-full", path, expanded], check=True)
    found = {"Distribution": xml(expanded / "Distribution")}
    for item in sorted(expanded.iterdir()):
        if item.suffix == ".pkg":
            found[f"{item.name}: PackageInfo"] = xml(item / "PackageInfo")
            found |= {f"{item.name}: {k}": v for k, v in mac_files(item / "Payload").items()}
            found[f"{item.name}: contents"] = sorted(p.name for p in item.iterdir())
        elif item.is_dir():
            found |= {f"{item.name}: {k}": v for k, v in files(item).items()}
    return found


def inno_header(data):
    """The compiled script in an Inno Setup installer: its settings, files, components and code."""
    start = data.rfind(b"Inno Setup Setup Data (")
    if start < 0:
        raise SystemExit("Not an Inno Setup installer")
    version = data[start:start + 64].rstrip(b"\0").decode()
    # Inno Setup 6.7 writes a CRC, the size as 8 bytes and whether it's compressed, a little after
    # the version. Then come 4096-byte pieces, each after its own CRC.
    for at in range(start + 64, start + 200):
        crc, size, compressed = struct.unpack_from("<IqB", data, at)
        if 0 < size < len(data) and compressed <= 1 and zlib.crc32(data[at + 4:at + 13]) == crc:
            break
    else:
        raise SystemExit(f"Can't read the header of {version}: its layout may have changed")
    at, end, raw = at + 13, at + 13 + size, b""
    while at < end:
        piece = data[at + 4:min(at + 4 + 4096, end)]
        if zlib.crc32(piece) != struct.unpack_from("<I", data, at)[0]:
            raise SystemExit(f"The header of {version} is damaged")
        raw += piece
        at += 4 + len(piece)
    if compressed:
        properties, dictionary = struct.unpack_from("<BI", raw)
        lzma1 = {"id": lzma.FILTER_LZMA1, "dict_size": dictionary, "lc": properties % 9,
                 "lp": properties // 9 % 5, "pb": properties // 45}
        raw = lzma.LZMADecompressor(lzma.FORMAT_RAW, filters=[lzma1]).decompress(raw[5:])
    return version, raw


def inno_strings(raw):
    """The texts in the header, for a readable difference."""
    return [m.decode("utf-16le") for m in re.findall(rb"(?:[ -~]\0){4,}", raw)]


def windows_exe(path, _work):
    version, raw = inno_header(path.read_bytes())
    return {"Inno Setup": version, "texts": inno_strings(raw), "compiled script": hashlib.sha256(raw).hexdigest()}


def deb(path, work):
    unpacked = work / "deb"
    subprocess.run(["dpkg-deb", "--raw-extract", path, unpacked], check=True)
    owners = sorted({line.split()[1] for line in output("dpkg-deb", "--contents", path).splitlines()})
    return {**files(unpacked), "control": (unpacked / "DEBIAN/control").read_text(encoding="utf-8"), "owners": owners}


# The tags of the header that say when and where it was built, or sum up the ones compared.
RPM_IGNORED = re.compile(r"^(BUILD(TIME|HOST)|COOKIE|FILEMTIMES|.*(SHA\d|SIG|DIGEST|HEADER|MD5|PAYLOAD|SIZE).*|OLDFILENAMES|FILE(INODES|DEVICES|RDEVS)|RPMVERSION)$")


def rpm(path, _work):
    tags = [t for t in output("rpm", "--querytags").split() if not RPM_IGNORED.match(t)]
    found = {}
    for tag in tags:
        value = subprocess.run(["rpm", "-qp", "--qf", f"[%{{{tag}}}\\n]", str(path)], capture_output=True, encoding="utf-8")
        if value.returncode == 0 and value.stdout.strip() not in ("", "(none)"):
            found[tag] = value.stdout
    # Each file's path, size, digest, mode, owner and flags. The time is the third field.
    found["files"] = [line.split(" ")[:2] + line.split(" ")[3:] for line in output("rpm", "-qp", "--dump", path).splitlines()]
    return found


def arch(path, work):
    unpacked = work / "arch"
    unpacked.mkdir()
    subprocess.run(["tar", "--zstd", "-xf", path, "-C", unpacked], check=True)
    info = [line for line in (unpacked / ".PKGINFO").read_text(encoding="utf-8").splitlines()
            if not line.startswith(("#", "builddate"))]
    found = files(unpacked)
    # .BUILDINFO and .MTREE hold times and the build folder. .MTREE's files are compared themselves.
    for name in (".BUILDINFO", ".MTREE", ".PKGINFO"):
        found[name] = "there" if name in found else "missing"
    return {**found, "package information": info}


# Packages only the shared scripts build, as ADR 0015 expects: these two plugins' own script made none for ARM64.
NEW_PACKAGES = re.compile(r"(open-lofi|open-convolution-reverb)/\1-[0-9.]+-linux-(arm64\.deb|aarch64\.rpm|aarch64\.pkg\.tar\.zst)")

READERS = {".pkg": macos_pkg, ".exe": windows_exe, ".deb": deb, ".rpm": rpm, ".zst": arch}


def differences(old, new):
    """What differs between two {what: value}, as messages."""
    messages = []
    for key in sorted(old.keys() | new.keys()):
        a, b = old.get(key, "nothing"), new.get(key, "nothing")
        if a != b:
            # Of two long lists or texts, only the parts that differ.
            if isinstance(a, list) and isinstance(b, list):
                a, b = [x for x in a if x not in b] or a, [x for x in b if x not in a] or b
            messages.append(f"{key}:\n    old {str(a)[:1500]}\n    new {str(b)[:1500]}")
    return messages


def compare(old, new, read):
    """Compares what `read` finds in two paths, and prints how much was equal. Returns the differences."""
    with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
        before, after = read(old, Path(a)), read(new, Path(b))
    if not before:
        raise SystemExit(f"Nothing to compare in {old}")
    found = differences(before, after)
    print(f"{new.name}: {len(before.keys() | after.keys()) - len(found)} things equal, {len(found)} different")
    return [f"{new.name}: {d}" for d in found]


def compare_folders(old, new):
    """Compares every package in two installers folders. A package only one has is a difference."""
    names = lambda folder: {p.relative_to(folder).as_posix() for p in folder.glob("*/*") if p.suffix in READERS}
    before, after = names(old), names(new)
    if not before:
        raise SystemExit(f"No packages in {old}")
    expected = {name for name in after - before if NEW_PACKAGES.fullmatch(name)}
    for name in sorted(expected):
        print(f"{name}: new, as ADR 0015 expects")
    found = [f"{name}: only the {'old' if name in before else 'new'} scripts build it" for name in sorted((before ^ after) - expected)]
    for name in sorted(before & after):
        found += compare(old / name, new / name, READERS[Path(name).suffix])
    return found


# Installing the last public release and then the new package.

def windows_installed():
    """{uninstall entry: its values} of what's installed from hamelatoire."""
    import winreg
    found = {}
    for view in (winreg.KEY_WOW64_64KEY, winreg.KEY_WOW64_32KEY):
        with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", 0, winreg.KEY_READ | view) as root:
            for i in range(winreg.QueryInfoKey(root)[0]):
                name = winreg.EnumKey(root, i)
                with winreg.OpenKey(root, name) as key:
                    values = {v[0]: v[1] for v in (winreg.EnumValue(key, j) for j in range(winreg.QueryInfoKey(key)[1]))}
                if values.get("Publisher") == "hamelatoire":
                    found[name] = values
    return found


def windows_snapshot(package):
    """Installs an installer and returns what's there after: its files and its uninstall entry."""
    subprocess.run([str(c) for c in INSTALL["exe"](package.resolve())], check=True)
    found = {}
    for entry, values in windows_installed().items():
        found |= {f"{entry}: {k}": v for k, v in values.items() if k != "InstallDate"}
        # The uninstaller's log grows with each install.
        found |= {f"{values['InstallLocation']}{k}": v for k, v in files(Path(values["InstallLocation"])).items() if k != "unins000.dat"}
    for folder in ("VST3", "CLAP"):
        plugins = Path(os.environ["CommonProgramW6432"]) / folder
        found |= {f"{folder}/{k}": v for k, v in files(plugins).items()}
    return found


def installed(form, values):
    """{package: version} of what's installed of this plugin."""
    if form == "pkg":
        prefix = values["macos_package"] + "."
        ids = [i for i in output("pkgutil", "--pkgs").split() if i.startswith(prefix)]
        return {i: re.search(r"^version: (.*)$", output("pkgutil", "--pkg-info", i), re.M)[1] for i in ids}
    if form == "exe":
        # The other plugins this run installed are there too. The name finds a second copy with another AppId.
        name = re.compile(re.escape(values["title"]) + r"( version)?( [0-9.]+)?")
        return {k: v["DisplayVersion"] for k, v in windows_installed().items()
                if k.startswith(f"{{{values['windows_app_id']}}}") or name.fullmatch(v.get("DisplayName", ""))}
    query = {"deb": ["dpkg-query", "-W", "-f", "${Package} ${Version}\n"], "rpm": ["rpm", "-qa", "--qf", "%{NAME} %{VERSION}\n"],
             "zst": ["pacman", "-Q"]}[form]
    return {name: version for name, version in (line.split() for line in output(*query).splitlines())
            if name.startswith("open-") and name == values["linux_package"]}


INSTALL = {
    "pkg": lambda p: ["sudo", "installer", "-pkg", p, "-target", "/"],
    "exe": lambda p: [p, "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"],
    "deb": lambda p: ["apt-get", "install", "-y", p],
    "rpm": lambda p: ["dnf", "install", "-y", p],
    "zst": lambda p: ["pacman", "-U", "--noconfirm", p],
}


def update(published, new, values):
    """Installs the published package, then the new one, and checks the second replaced the first."""
    form = new.suffix[1:]
    problems = []
    seen = []
    for package in (published, new):
        print("+ install", package, flush=True)
        subprocess.run([str(c) for c in INSTALL[form](package.resolve())], check=True)
        seen.append(installed(form, values))
        print(seen[-1])
    before, after = seen
    if not before or before.keys() != after.keys():
        problems.append(f"{new.name}: {sorted(before)} were installed, and after the update {sorted(after)}")
    version = re.search(r"-(\d+\.\d+\.\d+)-", new.name)[1]
    problems += [f"{new.name}: {name} is still {v} after the update" for name, v in after.items() if not v.startswith(version)]
    return problems


def switched(base):
    """The crates that got a packaging.toml since `base`, where they had their own scripts."""
    from plugin_root import find
    changed = output("git", "diff", "--name-only", "--diff-filter=A", f"{base}...HEAD", "--", "plugins/*/packaging.toml", cwd=ROOT).split()
    repos = [path.split("/")[1] for path in changed]
    return [find(repo)[1] for repo in repos
            if output("git", "ls-tree", base, "--", f"plugins/{repo}/au/", f"plugins/{repo}/installer/", cwd=ROOT)]


def plan(base, crates):
    """The build matrix's inputs: the crates and the versions to give them, one patch after their last release."""
    from plugin_root import find
    from release_plan import bump
    tags = output("git", "tag", "--list", cwd=ROOT).split()
    releases = [{"repo": find(c)[0], "crate": c, "version": bump(tags, find(c)[0], "patch")} for c in crates or switched(base)]
    return {"crates": " ".join(r["crate"] for r in releases), "releases": json.dumps(releases)}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    p = commands.add_parser("plan")
    p.add_argument("--base", required=True)
    p.add_argument("--crates", default="", help="these instead of the ones that switched")
    for name in ("compare", "bundled", "installed", "update"):
        p = commands.add_parser(name)
        p.add_argument("old", type=Path)
        p.add_argument("new", type=Path)
    args = parser.parse_args(argv)
    if args.command == "plan":
        for key, value in plan(args.base, args.crates.split()).items():
            print(f"{key}={value}")
        return 0
    if args.command == "compare":
        problems = compare_folders(args.old, args.new)
    elif args.command == "bundled":
        problems = compare(args.old, args.new, lambda folder, _: bundles(folder))
    elif args.command == "installed":
        problems = []
        for new in sorted(args.new.glob("*/*.exe")):
            problems += compare(args.old / new.parent.name / new.name, new, lambda package, _: windows_snapshot(package))
    else:
        from plugin_packaging import read
        problems, tried = [], 0
        for new in sorted(p for p in args.new.glob("*/*") if p.suffix in READERS):
            values = read(ROOT / "plugins" / new.parent.name)
            kind = re.sub(r"\d+\.\d+\.\d+", "*", new.name)
            for published in args.old.glob(f"{new.parent.name}/{kind}"):
                problems += update(published, new, values)
                tried += 1
        if not tried:
            raise SystemExit("No published package to update from")
    for problem in problems:
        print(f"::error::{problem}")
    print("No unexpected differences." if not problems else f"{len(problems)} differences.")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
