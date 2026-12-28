---
status: accepted
---

# A macOS AUv3, wrapped by clap-wrapper like the AUv2

Some hosts load only AUv3 extensions, and an AUv3 runs out of process in its own sandbox. This adopts Open Bass Pedalboard's ADR 0073: the AUv3 is the same universal CLAP as the AUv2, wrapped a second time by clap-wrapper v0.18.0, with no Rust changes.

## Decision

- The scripts below are the family's, in the repository's root (root ADR 0015). This plugin's identities and file access are in its `packaging.toml`.
- `packaging/au/CMakeLists.txt` adds an appex target, `plugin_auv3`, and a host app, `plugin_auv3_app`. These exist only under the Xcode generator, which clap-wrapper needs to link an appex. `packaging/au/build-auv3.sh` configures with `-G Xcode` and writes `target/bundled/Tuner AUv3.app`. It needs Xcode itself. Its deployment target is macOS 12 (`AUV3_DEPLOYMENT_TARGET`), since Xcode 27 refuses lower targets for the appex even though clap-wrapper's code needs macOS 11.
- The script copies the CLAP into the appex and signs from the inside out, with `packaging/au/auv3-file-access.entitlements`. The entitlements allow the sandbox, network client access (the update check, ADR 0015) and user-selected files. The tuner loads no files: that last one came with the copied file, and can go in a release of its own.
- `packaging/au/patches/clap-wrapper-main-thread.patch` is applied to both Audio Units. It makes clap-wrapper's CLAP thread check answer for AppKit's main thread only, so nice-plug queues editor work instead of running it on the XPC thread.
- `packaging/au/patches/clap-wrapper-stepped-values.patch` keeps the value a host set through a state restore. Around a reset the host saves and restores the AU's state, and clap-wrapper then refreshed its value cache from the plugin, which had snapped or rounded the value, so `auval` sometimes failed "Parameter did not retain set value when Initialized". The cache now keeps the host's value when the plugin shows it as it shows its own. Drop it once clap-wrapper does the same.
- Identities, permanent like the AUv2's (ADR 0010):
  - AUv2: `Tunr` (unchanged).
  - AUv3: subtype `Tun3`, manufacturer `Hmlt`, type `aufx`. Its own subtype keeps the two from being chosen for the same saved project.
  - Host app: `com.hamelatoire.tuner-auv3`. The appex: `com.hamelatoire.tuner-auv3.extension`, as clap-wrapper requires.
- CI builds the app on the macOS job, registers its extension with `pluginkit`, and runs `auval -v aufx Tun3 Hmlt`.

## Consequences

- The macOS installer does not offer an AUv3 choice yet (`macos_auv3` in `packaging.toml`). The AUv3 ships in the plugins zip with the AUv2, as the app does.
- Builds are ad-hoc signed like the other formats. A player may need to open the host app once from `/Applications` before hosts list the AUv3.
- A clap-wrapper bump changes both wrappers and must carry the patch. Check `auval` for both.
- The AUv3 has not been run in a host here; the first CI run is its first `auval` check.
