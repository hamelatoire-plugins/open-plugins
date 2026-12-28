---
status: accepted (built)
---

# One set of packaging scripts, and a data file per plugin

The Audio Unit, installer and Linux package scripts are in one shared folder, `packaging/`. Each plugin keeps only what is particular to it, in `plugins/<repo>/packaging.toml`. This replaces the arrangement of [ADR 0012](0012-each-plugin-builds-its-own-installers.md).

The risk is a changed identity ([ADR 0010](0010-saved-identities-and-the-registry.md)): a new AU code breaks saved sessions, and a new `AppId` or package name makes an update install a second copy. So the identities are recorded in a file of their own and checked before any script moves.

## What differs today

Measured on 2026-12-26: 39 of the 74 plugins have these scripts, 279 files and about 22,000 lines. The copies were compared with each plugin's names replaced by placeholders and the comments removed. The table for every plugin is in this ADR's pull request.

| File | Copies | Real versions | What the versions are |
|---|---|---|---|
| `au/build.sh` | 38 | 1 | |
| `au/CMakeLists.txt` | 38 | 2 | 25 build an AUv2, 13 an AUv2 and an AUv3 |
| `au/build-auv3.sh` | 13 | 1 | |
| `au/auv3.entitlements` | 13 | 2 | 6 let the user pick files, 7 don't |
| `au/clap-wrapper-*.patch` | 13 of each | 1 of each | |
| `installer/macos/build.sh` | 38 | 2 | 12 offer the AUv3, 26 don't |
| `installer/windows/build.ps1` | 38 | 1 | |
| `installer/windows/*.iss` | 38 | 2 | 2 can include an AAX plugin (Open Guitar Tuner, Open Loudness Meter) |
| `installer/linux/build.sh` | 36 | 2 | 34 build x86_64 and ARM64, 2 only x86_64 |

The other true variations:

- **AU type:** 34 effects (`aufx`), 3 MIDI processors (`aumi`: Open Chord Generator, Open MIDI Humanizer, Open Step Sequencer) and 1 instrument (`aumu`: Open Pad Sampler). No file has a sidechain setting.
- **Missing formats:** Open Pitch to MIDI has no AU, Open Guitar Tuner and Open Wave Editor have no Linux packages, and Open MIDI Humanizer has only an AU.
- **Two bundle names have spaces** (Open Loudness Meter, Pitch to MIDI). Their Linux scripts quote paths that the others don't, so the shared one quotes them.
- **The clap-wrapper patches reach the AUv2 too.** `clap-wrapper-main-thread.patch` changes code both formats compile. So the 13 plugins with an AUv3 have an AUv2 that behaves differently from the other 25, and the shared scripts must keep that.

### Drift that looks wrong

| Plugin | File | What's wrong |
|---|---|---|
| open-midi-humanizer | `au/CMakeLists.txt` | **Its AU has Open Step Sequencer's bundle identifier,** `com.hamelatoire.step-sequencer`. Its build targets have that plugin's name too. Never released. |
| open-chord-generator | `installer/linux/build.sh` | The package description is Open Step Sequencer's. Never released. |
| open-convolution-reverb | `installer/linux/build.sh` | The package description is Open IR Loader's, part of the skeleton on the roadmap. Never released. |
| open-lofi, open-convolution-reverb | `installer/linux/build.sh` | No `--arch`, so no ARM64 packages. |
| open-compressor, open-flanger, open-gate, open-guitar-tuner | `au/auv3.entitlements` | The AUv3 may open files the user picks, but no file dialog was found in their source. Harmless, but more access than they need. |
| open-guitar-tuner | `au/auv3.entitlements` | A comment about NAM captures, copied from Open Bass Pedalboard. |
| open-auto-pitch, open-de-esser, open-ir-loader | `au/clap-wrapper-main-thread.patch` | A comment names another plugin. |

`scripts/identities.py` missed the first one because it reads AU codes, not bundle identifiers.

## The identities in these files

| Identity | Where | Pattern today | If it changed |
|---|---|---|---|
| AU type, manufacturer, subtype | `au/CMakeLists.txt` | `Hmlt`, with a subtype of its own for each AUv2 and AUv3 | Saved sessions lose the plugin |
| AU bundle identifiers | `au/CMakeLists.txt` | The `CLAP_ID`; the AUv3 app adds `-auv3`, its extension `-auv3.extension` | macOS sees another plugin; the AUv3 loses its sandbox folder and presets |
| Windows `AppId` | `installer/windows/*.iss` | One GUID per plugin | The update installs beside the old version, with two uninstall entries |
| macOS package identifiers | `installer/macos/build.sh` | `com.hamelatoire.<repo>.<format>` | macOS starts a new receipt instead of updating the old one |
| Linux package name | `installer/linux/build.sh` | `<repo>` | The package manager sees another package, whose files conflict with the old one's |
| macOS app identifier | `installer/app/package.sh` | `com.hamelatoire.open-guitar-tuner.app`, the only one | macOS asks for the microphone again |

Every plugin follows these patterns except Open MIDI Humanizer, above. The upgrade behaviour must stay the same too:

- **Windows** removes the old VST3 folder before it copies the new one.
- **macOS** replaces a newer copy, and installs to the standard folder even if the user moved the plugin.
- **Linux** keeps package release number 1 and the same dependencies.

## The design

**`plugins/<repo>/packaging.toml`** holds flat `key = "value"` lines, because the scripts run on Python 3.10, which has no TOML reader:

```toml
title = "Open Gate"
summary = "A noise gate and downward expander (VST3 and CLAP)"
description = "Threshold-driven gating and downward expansion with a sidechain input, …"

# Saved identities: never change them (ADR 0010).
au_type = "aufx"
au_subtype = "Gate"
au_identifier = "com.hamelatoire.gate"
auv3_subtype = "Gat3"
auv3_identifier = "com.hamelatoire.gate-auv3"
windows_app_id = "5C49D8A9-6694-4F11-8BC0-FEAF25B46135"
macos_package = "com.hamelatoire.open-gate"
linux_package = "open-gate"

auv3_file_access = "yes"
```

- **A plugin without a format leaves its lines out.** Identities are written in full, never worked out from the plugin's name, so renaming something else can't change one.
- **An unknown key, or half of a format's keys, is an error.**
- **`macos_auv3 = "no"`** keeps an AUv3 out of the macOS installer. Only Open Guitar Tuner has it, because its installer never offered one.
- The bundle name stays in the root `bundler.toml`, and the version in `Cargo.toml`.

**`packaging/`** holds the only copy of each script: `au/` (with the clap-wrapper pin and `patches/`), `macos/`, `windows/` and `linux/`. `scripts/plugin_packaging.py` reads the data file, `scripts/plugin_root.py` gives each plugin an empty `target/` of its own to build in, and `scripts/plugin_installers.py` passes the values in, as `PLUGIN_*` environment variables. The patches are applied only for a plugin with an AUv3, as today.

**What stays with the plugin:** Open Guitar Tuner's `installer/app/`, and the `aax/` folders of the two plugins that have one, which CI doesn't build. The shared Windows installer offers a signed AAX plugin when one is beside the plugin's other bundles.

**A change to `packaging/`** builds the plugins with a `packaging.toml`, not all 74 (`scripts/affected.py`).

### How no identity changes

1. **A record made first.** `packaging/identities.json` lists every identity above for every plugin, read from today's scripts before anything moves. It has the values users have, so an AU's three codes are one entry and each macOS package is written in full.
2. **A test on every pull request.** `scripts/identities.py` compares each plugin's current values, from its old scripts or its `packaging.toml`, with the record. It fails on a value that is changed, missing or shared by two plugins, and names the plugin with the old and new values.
3. **A released plugin's entry only grows.** The same check compares the record with the one on `main` and refuses a changed or removed identity, so editing both files together doesn't get past it. A plugin that was never released can still change, with `scripts/identities.py --record`.
4. **The record is checked against the published releases once,** for the 36 released plugins, because users have those and not the source. `checked_release` in an entry is the release it was compared with, and marks the plugin as released. A `<repo>/vX.Y.Z` tag here does too, for later releases.

   Done on 2026-12-26, by reading the installers of each plugin's last release: all 296 identities in them match the source. Open Guitar Tuner's AUv3 is the one part of a released plugin's entry that was never published.
5. **Built packages are read back.** The comparison below reads the identities from the finished packages, not from the scripts.

The record is also the family's identity registry, with every plugin's CLAP and VST3 IDs ([ADR 0010](0010-saved-identities-and-the-registry.md)).

## Order of work

Each step is one pull request without a release label.

1. **Fix the wrong files** in the three unreleased plugins, so the record doesn't keep a mistake. Open MIDI Humanizer's AU becomes `com.hamelatoire.open-midi-humanizer`, its `CLAP_ID`, as in every other plugin (agreed 2026-12-26). Proof: the identity check, extended to bundle identifiers.
2. **Add the record and its check.** No package changes. Proof: tests that change one value of each kind and expect a failure, and the comparison with the published releases. The check learns to read `packaging.toml` in step 3, with the first one.
3. **Add `packaging/` and switch Open Limiter,** which is released and has no AUv3. `plugin_installers.py` uses the shared scripts for a plugin with a `packaging.toml`, and its own scripts otherwise. This also adds the comparison workflow.
4. **Switch Open Gate,** which has everything: an AUv3, file access and ARM64 packages.
5. **Switch the other plugins with no AUv3,** in groups of about eight.
6. **Switch the other plugins with an AUv3,** in two groups.
7. **Switch the special cases last:** Open Guitar Tuner, Open Loudness Meter, Open Pitch to MIDI, Open Wave Editor and the four that aren't released.
8. **Remove the old path:** the code in `plugin_root.py` that reads each plugin's scripts, the generated `bundler.toml` and the comparison workflow. Mark ADR 0012 superseded.

A plugin's own scripts are deleted in the pull request that switches it, so going back is one revert.

### Proving each switch

This was done for all 40 plugins on 27 and 28 December 2026, and the workflow and its script were then deleted.

`compare-packages.yml` builds a plugin's bundles once, then packages them twice: with the scripts on `main` and with the branch's. It runs on every pull request that gives a plugin a `packaging.toml`, for that plugin, and by hand for any. `scripts/compare_packages.py` compares the two results:

| Package | Compared |
|---|---|
| Audio Units | Every file, the executable and `Info.plist` included, and the entitlements; `auval` on the new one. An AUv3's code is compared without its signature, which holds the comments of its entitlements file |
| macOS `.pkg` | Package identifiers, versions, install folders, file lists, component settings, choices |
| Windows installer | The script as Inno Setup compiled it, from the installer's header; then, once installed, the files and the uninstall entry |
| Linux packages | All metadata, file list, permissions, file contents |

- **The files won't match byte for byte,** because of timestamps, signatures and build paths. The comparison ignores only a named list of those.
- **Any other difference fails,** unless the pull request lists it as expected. One is expected: ARM64 packages for Open Lo-fi and Open Convolution Reverb.
- **Updates are tried for real** for every plugin that switches and has a release: install the last public release, then the new package, and check that there is one receipt, one uninstall entry or one package.
- **Windows needs this workflow,** since `build.yml` doesn't build it on a pull request (ADR 0009).

## Considered Options

- **One data file per plugin and shared scripts (recommended).** A fix is made once, a plugin's data is in its own folder, and a change to it builds only that plugin.
- **One table for all plugins,** as `bundler.toml` is: easy to compare, but every plugin's pull request edits the same file.
- **`[package.metadata]` in each `Cargo.toml`:** no new file, but the scripts would need `cargo` to read it, and the Linux package containers don't have it.
- **Generate each plugin's scripts from templates and commit them:** the smallest change to CI, but it keeps 279 files and every fix still touches 39 plugins.
- **Keep the copies and test that they match:** no risk to identities, but the same repeated work.
- **Rewrite everything in Python during the merge:** one language, but it changes how packages are built at the same time as where they are built, so a difference would be harder to explain.

## Settled questions

The user decided these on 2026-12-26. None is part of the merge, which changes no package beyond the differences listed above; the later work is on the roadmap.

1. **The 25 plugins with only an AUv2 don't get the main-thread patch in this work.** It changes how they run and needs a check in Logic.
2. **Four AUv3s lose the file access they don't seem to use, later:** Open Compressor, Open Flanger, Open Gate and Open Guitar Tuner, in a pull request of their own, after trying their presets in a host.
3. **Open Guitar Tuner and Open Wave Editor get Linux packages, and the tuner's macOS installer its AUv3, after the merge.** Each is then a few lines of data, but a new download to support. The tuner's ADR 0018 leaves the AUv3 out "yet".
4. **Open Pitch Shifter's AU stays an `aufx`.** It takes MIDI notes, and Apple's type for an effect that takes MIDI is `aumf`, so its MIDI is to be tested in Logic. If it doesn't work, a second AU is added beside the first, because the type is a saved identity.

## Consequences

- A clap-wrapper update, a new Linux dependency or an installer fix becomes one change, and one that builds and packages every plugin with a `packaging.toml`.
- A mistake in a shared script reaches every plugin at its next release. The comparison covers the switch; after it, the identity check, `auval` and the install checks in `build.yml` remain.
- A fix in `packaging/` releases nothing by itself: a release label covers only the plugins whose folder changed (ADR 0008).
- A new plugin needs one data file and an entry in the record, not a copied folder.
