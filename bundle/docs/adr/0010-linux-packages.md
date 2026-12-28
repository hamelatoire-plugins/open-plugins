---
status: accepted (built)
---

# Linux packages built from each plugin's Linux release

Linux users had to download every plugin's zip and copy its bundles into `~/.vst3` and `~/.clap` by hand. The bundle also builds `open-plugins-bundle-<version>-linux-amd64.deb` for Debian and Ubuntu, `open-plugins-bundle-<version>-linux-x86_64.rpm` for Fedora and `open-plugins-bundle-<version>-linux-x86_64.pkg.tar.zst` for Arch, from the same manifest as the Windows and macOS installers, and every release carries all three.

## The release asset contract

`installer/linux/build.sh` finds a plugin's Linux build by name and layout, as `build.ps1` and `build.sh` do for the other platforms ([ADR 0007](0007-release-assets-are-a-contract.md), [ADR 0009](0009-macos-installer.md)). Every plugin release must keep:

- an asset named exactly `<repo>-plugins-linux.zip`, for example `open-guitar-tuner-plugins-linux.zip`;
- inside it, at the top level, exactly one `<Name>.vst3` folder, with its `Contents/x86_64-linux/<Name>.so`, and one `<Name>.clap` file, as `cargo xtask bundle` writes them.

The script stops with an error when a zip breaks this, and when two plugins use the same bundle name.

## Where the files go

The packages install to the system-wide folders hosts scan by default, as the plugins' own Linux packages do (open-lofi's ADR 0017 sets that out for one plugin):

- `/usr/lib/vst3/<Name>.vst3` and `/usr/lib/clap/<Name>.clap`, for every plugin in the bundle;
- `/usr/share/licenses/open-plugins-bundle/COPYING`.

## The packages

- One payload, staged once by `build.sh` in `build/linux/root` and wrapped three ways. The packages hold no code of their own.
- **Package names are `open-plugins-bundle` in every format.** Like the Windows `AppId` ([ADR 0005](0005-same-files-as-the-per-plugin-installers.md)) and the macOS identifiers ([ADR 0009](0009-macos-installer.md)), never change them once published: the package manager uses them to upgrade and remove the bundle.
- The version comes from `--version`, as CI passes it. It must be `x.y.z`, so it is valid in all three formats.
- Runtime dependencies are the same list as the plugins' own packages, once per format: `libasound2`, `libgl1`, `libx11-xcb1`, `libxcb1`, `libxkbcommon0`, `libxcursor1` for Debian; `alsa-lib`, `mesa-libGL`, `libX11-xcb`, `libxcb`, `libxkbcommon`, `libXcursor` for Fedora; `alsa-lib`, `libglvnd`, `libxcb`, `libxkbcommon`, `libxcursor`, `libx11` for Arch. The list was checked against open-lofi, and the other plugins use the same toolkit, so a plugin that needs more should be added here too.
- The licence is GPL-3.0-or-later.
- The packages are not signed yet, as with the plugins' packages.

## Building and testing

- **Debian** is built with `dpkg-deb` on `ubuntu-22.04`.
- **Fedora** is built with `rpmbuild` inside a `fedora` container.
- **Arch** is built with `makepkg` inside an `archlinux` container, as a normal user.
- Each packaging job installs its package, checks that `/usr/lib/vst3` and `/usr/lib/clap` each hold one entry per plugin in the manifest, then removes the package and checks the plugins are gone.
- The packaging jobs don't download the Windows or macOS builds and don't need the plugins built. They only read the release zips, so they run in parallel with the other jobs. They aren't required checks, but the Release job waits for them, as it does for the macOS installer.
- `build.sh --skip-packages` downloads and stages only, with bash, curl, jq and unzip, so the staging can be checked on any system.

## Considered Options

- **Installing the plugins into `~/.vst3` and `~/.clap` from a script:** needs no root, but a script is a second installer to maintain, and it can't upgrade or remove through the package manager. Left as a manual step in the README.
- **One AppImage or tarball:** works on every distribution, but hosts can't see it without setup, and it doesn't upgrade or uninstall through the package manager.
- **Rebuilding the plugins from source:** this is how the bundle worked before the releases were used, and it only ever ships what the plugins' own CI last built. Repackaging the release zips keeps one source of truth ([ADR 0001](0001-bundle-built-from-the-plugins-releases.md)).

## Consequences

- The bundle's packages and the single-plugin packages install the same files. A user who installs `open-plugins-bundle` and a plugin package such as `open-lofi` gets a file conflict from the package manager, so they need one or the other. The README says so.
- A package has to be built on each distribution family for its library names and versions. A change to the dependency list has to be made in all three formats here and in the plugins' own packages.
- The packaging jobs only run on a Linux runner or container, and a bundle release is cut only once they pass.
