---
status: accepted (built)
---

# A macOS AUv3, wrapped by clap-wrapper like the AUv2

Some hosts load only AUv3 extensions, which run out of process in their own sandbox. As Open Bass Pedalboard does (ADR 0073 there), the same universal CLAP that makes the AUv2 (ADR 0010) is wrapped a second time.

## What is built

- The scripts below are the family's, in the repository's root (root ADR 0015). This plugin's identities and file access are in its `packaging.toml`.
- `packaging/au/CMakeLists.txt` adds the appex and the host app that carries it, only under the Xcode generator. `packaging/au/build-auv3.sh` builds them into `target/bundled/AutoPitch AUv3.app`, deployment target macOS 12, signed inside out with `packaging/au/auv3.entitlements` (sandbox and network client).
- `packaging/au/patches/clap-wrapper-main-thread.patch`, applied to both Audio Units, makes clap-wrapper answer the CLAP thread check honestly. Without it nice-plug touched its window from an XPC queue and the extension aborted.
- `packaging/au/patches/clap-wrapper-stepped-values.patch` keeps the value a host set through a state restore. Around a reset the host saves and restores the AU's state, and clap-wrapper then refreshed its value cache from the plugin, which had snapped or rounded the value, so `auval` sometimes failed "Parameter did not retain set value when Initialized". The cache now keeps the host's value when the plugin shows it as it shows its own. Drop it once clap-wrapper does the same.
- CI builds the app and runs `auval -v aufx Atp3 Hmlt`. The macOS installer has a fourth choice that puts the app in `/Applications`.

## Identity

- `aufx`, manufacturer `Hmlt`, subtype **`Atp3`**, not the AUv2's `Atpt`, so a project reopens the format it was saved with.
- Host app `com.hamelatoire.auto-pitch-auv3`, appex that plus `.extension`, installer package `com.hamelatoire.open-auto-pitch.auv3`.
- Hosts save these, so they never change.

## Consequences

- The sandbox keeps user presets and the update setting in the extension's container, apart from the other formats.
- Builds are ad-hoc signed: a user may need to open the app once before hosts list the AUv3.
- A clap-wrapper bump has to carry the patch and check `auval` for both.
- The app in the release's macOS zip may lose its executable bit on the way through CI's artifacts; the installer's copy keeps it.
- iOS is not built.
