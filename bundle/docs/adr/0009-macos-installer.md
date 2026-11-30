---
status: accepted (built)
---

# A macOS installer package built from each plugin's macOS release

Mac users had to download every plugin's zip, copy its bundles to the right folders and clear the quarantine flag by hand. The bundle also builds `open-plugins-bundle-<version>-macos.pkg`, from the same manifest as the Windows installer, and every release carries both.

## The release asset contract

`installer/macos/build.sh` finds a plugin's macOS build by name and layout, like `build.ps1` does for Windows ([ADR 0007](0007-release-assets-are-a-contract.md)). Every plugin release must keep:

- an asset named exactly `<repo>-plugins-macos-universal.zip` (for example `open-guitar-tuner-plugins-macos-universal.zip`), which the family's `build.yml` produces from the `<repo>-plugins-macos-universal` artifact;
- inside it, at the top level, exactly one `<Name>.vst3` bundle and one `<Name>.clap` bundle, and at most one `<Name>.component` (the clap-wrapper Audio Unit, with the CLAP inside it). A plugin without an Audio Unit, such as Pitch to MIDI today, simply isn't offered as one. Names may contain spaces.

## The package

- One component package per plugin per format, built with `pkgbuild`, installed to `/Library/Audio/Plug-Ins/VST3`, `/CLAP` and `/Components`: the system-wide folders, as the Windows installer uses `Common Files`.
- **Package identifiers are `com.hamelatoire.bundle.<repo>.<format>`**, with `<format>` one of `vst3`, `clap` and `au` (for example `com.hamelatoire.bundle.open-guitar-tuner.au`). macOS keeps a receipt under that identifier and upgrades it in place, so never change one, like the identities in [ADR 0008](0008-identity-registry.md).
- `productbuild` joins them with a generated `distribution.xml`. Its visible choices mirror the Windows wizard: **Plugin formats** (VST3, CLAP, Audio Unit) and **Plugins** (one per plugin). Each component package sits in a hidden choice that is selected when both its plugin and its format are ticked.
- The bundles are neither relocatable nor version-checked: the installer writes to the folder above even if the user moved an older copy elsewhere, and replaces the installed copy even if it is newer, as the Windows installer does.

## Signing

The plugins are only ad-hoc signed and there's no Apple Developer ID yet, so the pkg is unsigned. `build.sh` signs the plugin bundles and the pkg only when `MACOS_APP_IDENTITY` and `MACOS_INSTALLER_IDENTITY` are set, and CI sets them, then notarizes and staples, only when the certificate and Apple ID secrets exist (see the README).

## Considered Options

- **A `.dmg` with the bundles and an "Install" script, or drag-and-drop folders:** no format or plugin choices, and users would still clear quarantine by hand.
- **One component package per plugin with all its formats:** formats couldn't be unticked.
- **Installing to `~/Library/Audio/Plug-Ins`** (where the plugins' READMEs tell users to copy them): no admin password, but only for one user, and the `currentUserHome` domain makes the Installer ask a question most people can't answer.

## Consequences

- Renaming the macOS zip, nesting the bundles in a folder or adding a second bundle of a format breaks the macOS build, which then fails instead of shipping without the plugin. Change `build.sh` in the same pull request series.
- Files installed from a pkg aren't quarantined, so hosts load the unsigned plugins without `xattr`. Only opening the unsigned pkg needs the user's approval.
- macOS has no uninstaller for packages. The README lists the files to delete and the `pkgutil --forget` command.
- A user who also copied a plugin to `~/Library/Audio/Plug-Ins` has two copies; hosts may list both.
- The release job waits for both builds, so a failing macOS build blocks the Windows release too.
