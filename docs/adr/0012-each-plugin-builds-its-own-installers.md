---
status: superseded by ADR 0015
---

# Each plugin's own scripts build its Audio Unit and installers, for now

Every plugin with packages now uses the shared scripts of [ADR 0015](0015-one-set-of-packaging-scripts.md). This is how it worked until then.

A plugin keeps its `au/` and `installer/` folders when it moves in, unchanged, and `build.yml` runs them. These folders hold `au/build.sh`, `au/build-auv3.sh`, `installer/macos/build.sh`, `installer/windows/build.ps1` and `installer/linux/build.sh`. The scripts were written for a repository of their own: they read the bundle name from `$root/bundler.toml` and the bundles from `$root/target/bundled`. So before running them, `scripts/plugin_root.py` gives each plugin's folder what they expect:

- **`plugins/<repo>/bundler.toml`**, holding the plugin's entry from the root `bundler.toml`. It's generated and ignored by git.
- **`plugins/<repo>/target/`**, a target folder of the plugin's own, made empty each time, with copies of its `.vst3` and `.clap` in `bundled/`. Each plugin builds its Audio Unit there, so two plugins never share a CMake build folder. It isn't kept between runs as the workspace's `target/` is: clap-wrapper's Makefile build loses the Audio Unit's `AudioComponents` entry, which `auval` and every host read, when it reconfigures a folder it has already built in.

`scripts/plugin_installers.py` runs the plugin's scripts on each platform, for the plugins being **packaged**: the released ones on a push or a tag, and the affected ones on a pull request, the weekly run and a manual run (ADR 0009). It runs the checks each plugin's own workflow ran: `auval` on the Audio Units, the payload of each macOS component package, and installing and removing each Linux package. It runs a script only if the plugin has it, and passes `--arch aarch64` only to a Linux script that takes it. So each plugin builds the same kinds of asset it did before, and `scripts/check_assets.py` still refuses a release that drops one. `scripts/package.py` puts the installers and Linux packages in the plugin's release next to its zips, and the Audio Units in its macOS zip, as before.

A plugin's desktop app is built the same way. Open Guitar Tuner has one, `tuner-mic/`, a second crate in the plugin's folder with its own line in the workspace's `members`. A change to it counts as a change to the plugin, it gets the plugin's version in a release, and `installer/app/package.sh` builds and archives it on each platform, in the plugin's own target folder.

The third-party validators (clap-validator, and pluginval on Windows) run for the packaged plugins in their own jobs. A failure doesn't block a merge, as in the plugins' own workflows (each plugin's ADR on host tests and validators).

## Considered Options

- **One set of shared scripts now,** with each plugin keeping only its data (AU codes, installer `AppId`, title, formats). It's where this should end up, and why the family moved into one repository (ADR 0003). But the 20 released plugins' scripts have drifted into up to 20 versions of each file, and only 4 build an AUv3. Merging them first would hold up every release, and each difference risks a changed package identifier or AU code (ADR 0010).
- **Adapt each plugin's scripts to the workspace in its move:** no generated files, but every move would change build code, which a move doesn't (ADR 0006).

## Consequences

- A move stays code-free, and a moved plugin releases the same assets as before.
- About 70 copies of the scripts keep drifting until they're merged. The merge comes later, in one pull request, like a shared crate (ADR 0005), once most plugins are here and the differences can be compared side by side. It's on the roadmap.
- Running a plugin's scripts by hand needs the same preparation: `scripts/plugin_root.py <repo>` after `cargo xtask bundle`.
- A pull request still doesn't build Windows (ADR 0009), so a broken Windows installer is first seen by the weekly run, a manual run or a release. One that changes a macOS script does build macOS, but one that breaks an Audio Unit from the plugin's code is seen as late as Windows.
