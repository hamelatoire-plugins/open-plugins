# Open Key Detector

A plugin that listens to a track or a mix and names its key and scale (VST3 and CLAP, plus an Audio Unit and an AUv3 on macOS), in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## How it works

- `src/chroma.rs` runs on the audio thread: an FFT ten times a second, its peaks from 55 Hz to 5 kHz added up in 120 bins around the octave (10 cents each), faded by the Window (ADR 0003).
- `src/key.rs` runs in the editor: it finds the tuning from the fine bins, folds them into 12 pitch classes and correlates them with 24 rotated key profiles (ADR 0004, ADR 0005).
- `src/editor.rs` draws the key, the runners-up, the notes heard and a circle of fifths.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the AUv3 (ADR 0013), the Windows wizard (ADR 0009), the macOS package (ADR 0011) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0012) from (root ADR 0015).

## Commands

```sh
cargo test -p key_detector --lib           # chroma and key tests on synthetic chords in all 24 keys
cargo xtask bundle key_detector --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin key-detector-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the analysis and the key maths. The tests run at 22.05 kHz to stay quick in debug builds.

## Rules the code depends on

- **Real-time safe `process`:** the FFT runs on the audio thread and keeps running with the editor closed (ADR 0006). Allocate every buffer when the sample rate is set, and only ever `try_lock` the shared chroma there.
- **Only Reset forgets:** hosts call `Plugin::reset()` whenever playback restarts, so it must not clear what was heard (ADR 0006).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Profile` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's and AUv3's codes and identifiers (ADR 0010, ADR 0013), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0011) and the Linux package name (ADR 0012).
