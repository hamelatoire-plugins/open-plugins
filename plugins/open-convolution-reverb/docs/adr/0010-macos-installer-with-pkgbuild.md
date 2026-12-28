---
status: accepted (built)
---

# The macOS installer is a package built with pkgbuild and productbuild

From a zip, Mac users have to copy each bundle into the right folder and clear the quarantine flag by hand. So CI also builds `open-convolution-reverb-<version>-macos.pkg` with the family's `packaging/macos/build.sh`, in the repository's root, in the `macos-universal` job, and a release carries it next to the Windows installer ([ADR 0008](0008-windows-installer-with-inno-setup.md)) and the zips. It's the same approach as the bundle's macOS installer (open-plugins-bundle's ADR 0009), for this one plugin.

## The package

- One component package per format, built with `pkgbuild` from `target/bundled`, installed to `/Library/Audio/Plug-Ins/VST3`, `/CLAP` and `/Components`: the system-wide folders, as the Windows installer uses `Common Files`.
- `productbuild` joins them with a generated `distribution.xml` that has one choice per format under **Customize**, like the Windows installer's checkboxes. The Audio Unit choice is there whenever the build has one.
- **Package identifiers are `com.hamelatoire.open-convolution-reverb.<format>`**, with `<format>` one of `vst3`, `clap` and `au`. macOS keeps a receipt under that identifier and upgrades it in place, so never change one, like the `AppId` of the Windows installer. The bundle, which only ships released plugins, would install the same files under `com.hamelatoire.bundle.open-convolution-reverb.<format>`; whichever ran last owns the files.
- The bundles are neither relocatable nor version-checked: the installer writes to the folders above even if the user moved an older copy elsewhere, and replaces the installed copy even if it is newer, as the Windows installer does.
- CI checks that each component package holds exactly one bundle (`check_component_packages` in `scripts/plugin_installers.py`).

## Considered Options

- **A `.dmg` with the bundles to drag into folders:** no format choices, and users would still clear quarantine by hand.
- **Installing to `~/Library/Audio/Plug-Ins`** (the per-user folders): no admin password, but only for one user, and the `currentUserHome` domain makes the Installer ask a question most people can't answer.

## Consequences

- The package isn't signed or notarized, since there's no Apple Developer ID yet, so macOS refuses to open it until the user allows it. `build.sh` signs it when `MACOS_INSTALLER_IDENTITY` is set.
- Files installed from a package aren't quarantined, so hosts load the ad-hoc signed plugin without `xattr`.
- macOS has no uninstaller for packages. Removing the plugin means deleting its bundles and running `pkgutil --forget` on each identifier. The README should say so once there's a release.
- A user who also copied the plugin to `~/Library/Audio/Plug-Ins` has two copies; hosts may list both.
- The release waits for the macOS build, as before, so a failing package build blocks the release.
