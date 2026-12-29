# Pitch to MIDI

A plugin (VST3 and CLAP) that turns a guitar or bass into a MIDI controller, in Rust, built with nice-plug and egui. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                              # detection and note tracking on synthetic plucks
cargo xtask bundle pitch_to_midi --release    # target/bundled/Pitch to MIDI.vst3 and .clap
cargo run --release --bin pitch-to-midi-standalone -- --input-device ""
```

Check changes to the editor or the MIDI output in a host that takes MIDI from an audio effect, such as Reaper, Bitwig or Ableton Live, since the tests only cover detection and note tracking.

The opt-in update notice is `crates/update-notice`, at the root (the root's ADR 0017).

The window's colours and controls are `crates/look`, at the root, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

`packaging.toml` holds what the shared scripts in the root `packaging/` build the Windows wizard (ADR 0008), the macOS package (ADR 0011) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0012) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** the analyzer runs on the audio thread (ADR 0004). Allocate every buffer when the sample rate is set. `assert_process_allocs` fails debug builds that allocate in `process`, and the test `pushing_samples_never_allocates` checks the converter the same way. Add new per-sample work inside that test's loop.
- **Note tracking is tuned by tests:** the thresholds in `src/tracker.rs` and `src/analyzer.rs` (ADR 0005) are checked against synthetic plucks in `src/converter.rs`. Run `cargo test --lib` after changing any of them.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Range` variant `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID` in users' projects, and in `packaging.toml` Windows keys the installer on its `AppId` (ADR 0008), macOS the package on its identifier (ADR 0011) and Linux the packages on their name (ADR 0012). Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.
- **The detector is shared:** it's `crates/pitch-detect`, at the root, which the tuner, the pedalboard and other plugins use too.
- **Octave guard and Fine tuning are off by default** (ADR 0013), so old sessions send the same MIDI. `src/fine.rs` is the fine tuning.
- **The Setup view and the README give the same steps for Ableton Live** (ADR 0014): change both together, and `docs/screenshots/setup.png`.
- **Note names are shared:** they come from `crates/notes`, at the root, which three other plugins use.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0007). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.
