#!/usr/bin/env python3
"""Builds and checks each plugin's Audio Units, installers and Linux packages.

    scripts/plugin_installers.py macos   --crates "lofi gate" --out installers [--releases JSON] [--check]
    scripts/plugin_installers.py windows --crates "lofi gate" --out installers
    scripts/plugin_installers.py linux   --crates "lofi gate" --out installers --format deb [--arch aarch64] [--check]
    scripts/plugin_installers.py app     --crates "tuner" --out installers

Run it after `cargo xtask bundle` (bundle-universal on macOS). For each plugin it prepares the
plugin's folder (scripts/plugin_root.py), runs the scripts in packaging/ that the platform needs
(ADR 0015), and copies what they made to <out>/<repo>/. On macOS the Audio Units also go back into
the workspace's bundled folder, so they're in the plugin's macOS zip. What a plugin has is in its
packaging.toml, and a format it doesn't have is skipped. `app` builds the desktop app of a plugin
that has one, with the plugin's own script, for the platform it runs on.

With --check it runs what each plugin's own workflow checked: auval on the Audio Units, one
bundle in each macOS component package, and installing then removing each Linux package. These
install system-wide, so --check is for CI runners. Runs on Python 3.10.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

from package import ROOT, crate_version
import plugin_packaging
from plugin_root import describe, prepare

PACKAGING = ROOT / "packaging"


def run(command, cwd=None, env=None, check=True):
    print("+ " + " ".join(str(c) for c in command), flush=True)
    return subprocess.run([str(c) for c in command], cwd=cwd, env=env, check=check)


def group(title):
    print(f"::group::{title}", flush=True)


def endgroup():
    print("::endgroup::", flush=True)


def as_root(command):
    """The command, through sudo when not root (the containers run as root, the VMs don't)."""
    return command if os.name == "nt" or os.geteuid() == 0 else ["sudo", *command]


def auval(codes, attempts=1, arch=None):
    """Runs auval on the codes, retrying while macOS registers a fresh extension. With arch, runs
    it as that architecture (arch -x86_64 under Rosetta), which loads that half of an AUv2."""
    command = [*(["arch", f"-{arch}"] if arch else []), "auval", "-v", codes["type"], codes["subtype"], codes["manufacturer"]]
    for attempt in range(1, attempts + 1):
        if run(command, check=False).returncode == 0:
            return
        if attempt < attempts:
            print(f"auval attempt {attempt} failed; waiting for the registration")
            time.sleep(10)
    raise SystemExit(f"auval{' ' + arch if arch else ''} failed for {codes['type']} {codes['subtype']} {codes['manufacturer']}")


def has_rosetta():
    """Whether this Mac runs x86_64 code: Apple Silicon needs Rosetta for it."""
    return subprocess.run(["arch", "-x86_64", "/usr/bin/true"], capture_output=True).returncode == 0


def check_component_packages(packages):
    """Each component package in the macOS installer holds exactly one bundle (the plugins' own check)."""
    for component in sorted(packages.glob("*.pkg")):
        files = subprocess.run(["pkgutil", "--payload-files", str(component)], capture_output=True, text=True, check=True).stdout
        bundles = [f for f in files.splitlines()
                   if f.count("/") == 1 and not f.startswith("./._") and f.endswith((".vst3", ".clap", ".component", ".app"))]
        if len(bundles) != 1:
            raise SystemExit(f"{component} should hold one bundle, not {bundles}")
        print(f"{component.name}: {bundles[0]}")


def macos(info, folder, env, bundled, out, check):
    target = folder / "target"
    name = info["name"]
    if info["au"]:
        run([PACKAGING / "au/build.sh"], cwd=folder, env={**env, "MACOSX_DEPLOYMENT_TARGET": "11.0"})
        if check:
            components = Path.home() / "Library/Audio/Plug-Ins/Components"
            components.mkdir(parents=True, exist_ok=True)
            shutil.rmtree(components / f"{name}.component", ignore_errors=True)
            shutil.copytree(target / f"bundled/{name}.component", components / f"{name}.component", symlinks=True)
            run(["killall", "-9", "AudioComponentRegistrar"], check=False)
            auval(info["au"])
            # The AUv2 loads into auval's own process, so this tests its Intel half too. An AUv3
            # runs in its extension's process, native whatever the host, so it gets no Intel pass.
            if os.uname().machine == "arm64":
                if has_rosetta():
                    auval(info["au"], arch="x86_64")
                else:
                    print("::warning::Rosetta isn't installed on this runner, so the AUv2 wasn't validated as Intel")
    if info["auv3"]:
        run([PACKAGING / "au/build-auv3.sh"], cwd=folder, env=env)
        if check:
            # macOS registers an AUv3 from its host app, so install the app and register it first.
            app = target / f"bundled/{name} AUv3.app"
            installed = Path("/Applications") / app.name
            shutil.rmtree(installed, ignore_errors=True)
            shutil.copytree(app, installed, symlinks=True)
            for appex in (installed / "Contents/PlugIns").glob("*.appex"):
                run(["pluginkit", "-a", appex])
            run(["open", "-g", installed], check=False)
            time.sleep(5)
            run(["osascript", "-e", f'quit app "{installed}"'], check=False)
            run(["killall", "-9", "AudioComponentRegistrar"], check=False)
            auval(info["auv3"], attempts=3)
    # The Audio Units go in the macOS zip next to the VST3 and CLAP, as in the plugins' releases.
    for part in (f"{name}.component", f"{name} AUv3.app"):
        if (target / "bundled" / part).exists():
            shutil.rmtree(bundled / part, ignore_errors=True)
            shutil.copytree(target / "bundled" / part, bundled / part, symlinks=True)
    if info["macos_installer"]:
        run([PACKAGING / "macos/build.sh"], cwd=folder, env=env)
        if check:
            check_component_packages(target / "macos/packages")
        collect(target / "installer", "*-macos.pkg", out)


def windows(info, folder, env, out):
    if info["windows_installer"]:
        run(["pwsh", "-NoProfile", "-File", PACKAGING / "windows/build.ps1"], cwd=folder, env=env)
        collect(folder / "target/installer", "*-windows-setup.exe", out)


def bash():
    """The bash on the PATH. Windows looks for a bare `bash` in its system folder first, where it is
    the Windows Subsystem for Linux, not the Git Bash that the workflow runs in."""
    return shutil.which("bash") or "bash"


def app(info, folder, env, out):
    if info["app"]:
        run([bash(), "installer/app/package.sh"], cwd=folder, env=env)
        collect(folder / "target/app", "*-app-*", out)


INSTALL = {
    "deb": (lambda pkg: ["apt-get", "install", "-y", f"./{pkg}"], lambda repo: ["apt-get", "remove", "-y", repo], "*.deb"),
    "rpm": (lambda pkg: ["dnf", "install", "-y", f"./{pkg}"], lambda repo: ["dnf", "remove", "-y", repo], "*.rpm"),
    "arch": (lambda pkg: ["pacman", "-U", "--noconfirm", f"./{pkg}"], lambda repo: ["pacman", "-R", "--noconfirm", repo], "*.pkg.tar.zst"),
}


def linux(info, folder, env, out, form, arch, check):
    if not info["linux_packages"]:
        return
    command = ["bash", PACKAGING / "linux/build.sh", form, arch]
    if form == "arch" and os.geteuid() == 0:
        # makepkg refuses to run as root, so the container builds the Arch package as a normal user.
        if subprocess.run(["id", "builder"], capture_output=True).returncode != 0:
            run(["useradd", "--create-home", "builder"])
        run(["chown", "-R", "builder", folder, (folder / "target").resolve()])
        passed = [f"{key}={value}" for key, value in env.items() if key == "CARGO_TARGET_DIR" or key.startswith("PLUGIN_")]
        command = ["runuser", "-u", "builder", "--", "env", *passed, *command]
    installer = folder / "target/installer"
    run(command, cwd=folder, env=env)
    install, remove, pattern = INSTALL[form]
    # A package for another architecture can't be installed here: the Arch ARM64 package is
    # built in an x86_64 container, since Docker Hub has no ARM64 Arch image.
    if check and (arch == "x86_64") == (os.uname().machine == "x86_64"):
        package = next(installer.glob(pattern)).relative_to(folder)
        name = info["name"]
        run(as_root(install(package)), cwd=folder)
        for path in (f"/usr/lib/clap/{name}.clap", f"/usr/lib/vst3/{name}.vst3/Contents"):
            if not Path(path).exists():
                raise SystemExit(f"Installing {package} left no {path}")
        run(as_root(remove(info["packaging"]["linux_package"])))
        for path in (f"/usr/lib/clap/{name}.clap", f"/usr/lib/vst3/{name}.vst3"):
            if Path(path).exists():
                raise SystemExit(f"Removing {info['repo']} left {path}")
    collect(installer, pattern, out)


def collect(folder, pattern, out):
    found = sorted(folder.glob(pattern))
    if not found:
        raise SystemExit(f"Nothing matching {pattern} in {folder}")
    out.mkdir(parents=True, exist_ok=True)
    for path in found:
        shutil.copy2(path, out / path.name)
        print(f"Built {out / path.name}")


def crate_names(crates):
    """The crates in "a b" or "-p a -p b"."""
    return [c for c in crates.split() if c != "-p"]


def any_windows_installer(crates):
    """Whether any of the plugins has a Windows installer, which a release then signs (ADR 0025)."""
    return any(describe(crate)["windows_installer"] for crate in crate_names(crates))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("platform", choices=["macos", "windows", "linux", "app"])
    parser.add_argument("--crates", required=True, help='the plugins, as "a b" or "-p a -p b"')
    parser.add_argument("--out", type=Path, required=True, help="writes <out>/<repo>/...")
    parser.add_argument("--releases", default="[]", help="the release plan's JSON: released plugins get its version")
    parser.add_argument("--bundled", type=Path, help="the workspace's bundled folder (default: $CARGO_TARGET_DIR/bundled)")
    parser.add_argument("--format", choices=sorted(INSTALL), help="the Linux package format")
    parser.add_argument("--arch", default="x86_64", choices=["x86_64", "aarch64"], help="the Linux package architecture")
    parser.add_argument("--check", action="store_true", help="validate and install what was built (CI only)")
    args = parser.parse_args(argv)
    if args.platform == "linux" and not args.format:
        parser.error("linux needs --format")

    crates = crate_names(args.crates)
    versions = {r["crate"]: r["version"] for r in json.loads(args.releases)}
    bundled = args.bundled or Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "bundled"
    for crate in crates:
        info = describe(crate)
        group(f"{info['repo']} ({args.platform}{' ' + args.format if args.format else ''})")
        folder = prepare(crate, bundled)
        # The scripts read and write the plugin's own target/, never the workspace's.
        env = {**os.environ, "CARGO_TARGET_DIR": str(folder / "target"), **plugin_packaging.environment(
            info["packaging"], folder, info["repo"], crate, info["name"], versions.get(crate) or crate_version(folder))}
        out = args.out / info["repo"]
        if args.platform == "macos":
            macos(info, folder, env, bundled, out, args.check)
        elif args.platform == "windows":
            windows(info, folder, env, out)
        elif args.platform == "app":
            app(info, folder, env, out)
        else:
            linux(info, folder, env, out, args.format, args.arch, args.check)
        endgroup()
    return 0


if __name__ == "__main__":
    sys.exit(main())
