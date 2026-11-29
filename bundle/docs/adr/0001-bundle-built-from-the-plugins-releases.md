---
status: accepted (built)
---

# The bundle is built from the plugins' own releases

Installing nine plugins one installer at a time is tedious, so this repository builds one Windows installer that holds every plugin in the family, with a checkbox per plugin and per format. It doesn't build any plugin from source: `installer/windows/build.ps1` downloads `<repo>-plugins-windows.zip` from each plugin's GitHub release and packs what's inside with [Inno Setup](https://jrsoftware.org/isinfo.php), the same tool the per-plugin installers use. `plugins.json` lists the plugins in the order the installer shows them.

## Considered Options

- **Build every plugin from source here** (submodules or a cargo workspace): one source of truth for the code, but a slow CI run, nine nice-plug pins to keep in step, and a bundle that could ship code no plugin released on its own.
- **A downloader installer** that fetches the zips when it runs: a tiny installer, but it needs a network connection at install time and breaks if a release asset is renamed later.
- **A bootstrapper that runs each plugin's own installer:** nine elevated wizards in a row, or nine silent installs with nothing to choose.

## Consequences

- Only released code ships in the bundle. A plugin without a release is skipped with a warning and joins the bundle with its first release.
- The bundle depends on each plugin's release asset name and zip layout ([ADR 0007](0007-release-assets-are-a-contract.md)).
- Adding a plugin to the family means adding a line to `plugins.json`.
