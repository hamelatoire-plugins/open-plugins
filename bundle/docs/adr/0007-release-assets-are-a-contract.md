---
status: accepted (built)
---

# Each plugin's release assets are a contract with the bundle

`build.ps1` finds a plugin's Windows build by name and layout, so every plugin release must keep:

- an asset named exactly `<repo>-plugins-windows.zip` (for example `open-guitar-tuner-plugins-windows.zip`), which the family's `build.yml` produces by zipping the `<repo>-plugins-windows` artifact;
- inside it, at the top level, exactly one `<Name>.vst3` folder and one `<Name>.clap` file, as `cargo xtask bundle` writes them.

Releases are tagged `vX.Y.Z` and published as GitHub's latest release, not as drafts or pre-releases, since the bundle reads `releases/latest`.

## Consequences

- Renaming the artifact, adding a standalone `.exe` beside the bundles or nesting them in a folder breaks the bundle build, which then fails instead of shipping without the plugin. Change `build.ps1` in the same pull request series.
- A plugin can pick any bundle name: the bundle reads the names from the zip.
- The macOS zip is a contract too, for the macOS installer ([ADR 0009](0009-macos-installer.md)).
