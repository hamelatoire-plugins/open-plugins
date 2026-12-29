---
status: accepted (built)
---

# A macOS AUv3, wrapped by clap-wrapper like the AUv2

Some hosts load only AUv3, and an AUv3 runs out of process in a sandbox. So the universal CLAP inside the AUv2 ([ADR 0011](0011-audio-unit-through-clap-wrapper.md)) is wrapped a second time, as an app extension inside a small host app, `OpenLimiter AUv3.app`. The shared scripts build it from `packaging.toml` (root ADR 0015). It needs Xcode to build and macOS 12 to run.

## Identity (permanent)

- Effect `aufx`, manufacturer `Hmlt`, subtype **`Lmt3`**, beside the AUv2's `Limt`, so each saved project reopens the format it was saved with.
- App `com.hamelatoire.limiter-auv3`, extension `com.hamelatoire.limiter-auv3.extension`.
- Installer package `com.hamelatoire.open-limiter.auv3`, beside ADR 0013's.

## Consequences

- **No file access:** the plugin has no file dialog, so its sandbox allows only the network, for the update check.
- The sandbox keeps the user presets and the update setting in the extension's own container, apart from the other formats.
- The app goes to `/Applications` and has to be opened once so macOS lists the extension. Builds are ad-hoc signed.
- **The AUv2 changes too:** a plugin with an AUv3 has both wrapped with the patches in `packaging/au/patches/`, which this one's AUv2 didn't have before. Try it again in Logic before the release.
