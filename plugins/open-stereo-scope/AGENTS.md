# Open Stereo Scope

A stereo scope and correlation meter plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p stereo_scope --lib           # meter, monitor, ring and scope tests on synthetic signals
cargo xtask bundle stereo_scope --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin stereo-scope-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the measurement and the scope maths.

The opt-in update notice is `crates/update-notice`, at the root (the root's ADR 0017).

The window's colours and controls are `crates/look`, at the root, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

## Rules the code depends on

- **Real-time safe `process`:** the meters and the sample ring run on the audio thread (ADR 0004). Allocate every buffer when the plugin is created or the sample rate is set, and never lock there. Only `process` writes `SampleRing` (ADR 0003).
- **The scope and meters show the input:** the monitor mode and the output gain only change what leaves the plugin (ADR 0006).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Monitor` and `View` variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, the AU's manufacturer and subtype codes in `au/CMakeLists.txt` (ADR 0010), the installer's `AppId` (ADR 0009) and the macOS package identifiers (ADR 0012) and the Linux package names (ADR 0013).
