---
status: accepted (built)
---

# A macOS AUv3, wrapped by clap-wrapper like the AUv2

Ported from Open Bass Pedalboard's ADR 0073 and the Open Flanger port.

Some hosts load only AUv3 extensions. The AUv3 is the same universal CLAP as the AUv2 (ADR 0009), wrapped a second time by clap-wrapper v0.18.0.

- The scripts below are the family's, in the repository's root (root ADR 0015). This plugin's identities and file access are in its `packaging.toml`.
- `packaging/au/CMakeLists.txt` adds the appex and the host app that carries it, only under the Xcode generator. `packaging/au/build-auv3.sh` builds `target/bundled/IRLoader AUv3.app` and signs it from the inside out. It needs Xcode.
- `packaging/au/auv3-file-access.entitlements`: macOS registers only a sandboxed appex, with user-selected files and network client access (for the update check, ADR 0012).
- `packaging/au/patches/clap-wrapper-main-thread.patch`, applied to both Audio Units, makes clap-wrapper's CLAP thread check answer for AppKit's main thread only. The AUv3 calls the plugin from other queues while claiming the main thread, and nice-plug then touches the editor from there. Drop it once clap-wrapper or nice-plug handles that.
- `packaging/au/patches/clap-wrapper-stepped-values.patch` keeps the value a host set through a state restore. Around a reset the host saves and restores the AU's state, and clap-wrapper then refreshed its value cache from the plugin, which had snapped or rounded the value, so `auval` sometimes failed "Parameter did not retain set value when Initialized". The cache now keeps the host's value when the plugin shows it as it shows its own. Drop it once clap-wrapper does the same.
- The macOS installer has an **Audio Unit v3** choice that puts the app in `/Applications`; open it once so macOS lists the extension.
- CI builds it, registers it and runs `auval -v aufx Irl3 Hmlt`.

## Identity

Permanent, like the AUv2's: manufacturer `Hmlt`, subtype **`Irl3`** (the AUv2 is `Irld`, so both install side by side and a project reopens the format it was saved with), bundle identifiers `com.hamelatoire.ir-loader-auv3` and `.extension`, and the installer package `com.hamelatoire.open-ir-loader.auv3`.

## Consequences

- The sandbox keeps the AUv3's user presets and update setting in its own container, apart from the other formats.
- Builds are ad-hoc signed; wider distribution needs a Developer ID and notarisation.
- A clap-wrapper bump changes two wrappers and has to carry the patch.
- Not built or checked on the Mac here: the AUv3 build and `auval` are CI's job for this change.
