# Open Stereo Expander

A mono-compatible stereo expander plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p stereo_expander --lib           # expander, filter, delay and meter tests on synthetic signals
cargo xtask bundle stereo_expander --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin stereo-expander-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing and the meters.

The opt-in update notice is `crates/update-notice`, at the root (the root's ADR 0017).

The window's colours and controls are `crates/look`, at the root, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

`packaging.toml` holds what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0009), the Windows wizard (ADR 0008), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0014) from (root ADR 0015).

## Rules the code depends on

- **The mono fold-down never changes:** the expander only adds to, scales and filters the side, so `(L+R)/2` of the output equals that of the input (ADR 0003). The mono lows are a high-pass on the side for that reason, not `crates/crossover` (ADR 0015). `the_mono_sum_is_untouched_at_any_setting` checks it; keep it passing.
- **Real-time safe `process`:** the expander and the meters run on the audio thread (ADR 0004). Allocate every buffer when the plugin is created or the sample rate is set, and never lock there.
- **The meters show the stereo result:** the listen mode only changes what leaves the plugin (ADR 0005).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Listen` variant `#[id]`s, the `user-preset` persist key, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0009), the installer's `AppId` (ADR 0008), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0014). User preset files also store `CLAP_ID` and sit in a folder named after `Plugin::NAME` (ADR 0013).
- **User presets stay off the audio thread:** `crates/presets` reads and writes files, so it's only used from the editor (ADR 0013).
