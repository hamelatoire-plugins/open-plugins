# Open Chord Generator

A MIDI chord generator (VST3 and CLAP, plus an Audio Unit MIDI processor on macOS) in Rust, built with nice-plug. The lowest key held becomes the root of a chord in the chosen shape (ADR 0003). `README.md` covers the features, how to use and build it and the release process. `docs/design.md` says what is built and what comes next. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                   # chord shapes, voicings and the root rule
cargo xtask bundle chord_generator --release       # target/bundled/ChordGenerator.vst3 and .clap
cargo run --release --bin chord-generator-standalone -- --backend dummy
```

## Where things are

- `src/chord.rs`: the chord shapes (`Quality`), the intervals of each and `voicing()`, which applies the inversion, octave and MIDI range. Pure functions, tested on their own.
- `src/lib.rs`: parameters, the root rule (`target`), the chord that is sounding (`Sounding`, `silence`, `sync`) and the plugin type. Its tests are at the bottom.
- `src/main.rs`: the standalone entry point.
- `installer/`: the Windows wizard (`windows/`), the macOS package (`macos/`) and the Linux packages (`linux/build.sh`: .deb, .rpm and Arch, system-wide).
- `au/`: the Audio Unit, wrapped from the CLAP by clap-wrapper.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. The chord's notes live in a fixed `Voicing` array. `assert_process_allocs` fails debug builds that allocate in `process`.
- **No hanging notes** (ADR 0004): every note-on the chord sends goes through `sync`, and every change or stop goes through `silence`. Any new way for the chord to change must release it there.
- **The root is the lowest key held** (ADR 0003): keys are tracked as one bit each in `held`; don't change the rule without a new ADR.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's type, manufacturer and subtype codes in `au/CMakeLists.txt`, the installer's `AppId` and the package identifiers. Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests. Once the repository's ruleset is set up, it requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
