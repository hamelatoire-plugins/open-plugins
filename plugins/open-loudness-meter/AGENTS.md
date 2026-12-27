# Open Loudness Meter

A loudness meter plugin (VST3 and CLAP, plus AU and AAX through clap-wrapper) in Rust, built with nice-plug and egui. It measures to ITU-R BS.1770-4 and EBU R128. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p loudness --lib           # EBU Tech 3341/3342 cases on synthetic tones
cargo xtask bundle loudness --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin loudness-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the measurement.

The opt-in update notice is `crates/update-notice`, at the root (the root's ADR 0017).

The window's colours and controls are `crates/look`, at the root, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

## Rules the code depends on

- **Real-time safe `process`:** the meter runs on the audio thread, all the time (ADR 0004). Allocate every buffer in `Meter::new`.
- **Standard readings:** the Tech 3341 and 3342 tests in `src/meter.rs` must keep passing (ADR 0003). Don't loosen their tolerances to make a change pass.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Scale` and `Units` variant `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID` in users' projects. The AU's manufacturer and subtype codes in `au/CMakeLists.txt`, the installer's `AppId` and the macOS package identifiers (ADR 0013) are permanent too. The Linux package names (ADR 0014) are permanent as well, since the package manager upgrades and removes by them. The AAX build hashes the plugin's `VENDOR` and `CLAP_ID` into its Pro Tools IDs (ADR 0011), so those are permanent too.
