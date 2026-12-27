# Open Spectrum Analyzer

A real-time spectrum analyzer plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p spectrum_analyzer --lib           # spectrum and display tests on synthetic sines
cargo xtask bundle spectrum_analyzer --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin spectrum-analyzer-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the analysis and the curve maths.

The opt-in update notice is `crates/update-notice`, at the root (the root's ADR 0017).

The window's colours and controls are `crates/look`, at the root, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

## Rules the code depends on

- **Real-time safe `process`:** the FFT runs on the audio thread (ADR 0004). Allocate every buffer when the sample rate is set, and only ever `try_lock` the shared spectrum there.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Channel`, `View` and `Resolution` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes in `au/CMakeLists.txt` (ADR 0008), the installer's `AppId` (ADR 0007), the macOS package identifiers (ADR 0011) and the Linux package names (ADR 0012).
