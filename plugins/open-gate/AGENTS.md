# Open Gate

A noise gate and downward expander plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui, with a sidechain input, hysteresis, hold, lookahead, a ducking (Flip) mode and factory presets. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Layout

- `src/dsp.rs`: the gate itself, free of the plugin framework, and its tests.
- `src/lib.rs`: parameters, audio layouts with the sidechain bus, latency reporting, and the history the editor draws.
- `src/editor.rs`: the egui window: knobs, the scrolling waveform with thresholds and gain envelope, the open/closed light, and the simple and advanced views (ADR 0012). A new control goes in one view or the other; an advanced-only one also goes in `GateParams::hidden_changes`.
- `src/presets.rs`: the factory presets and the menu's logic (ADR 0013). A new parameter goes back to its default when a preset is applied; give it a value in the presets that need one, or add it to `KEPT` if presets should leave it alone.
- `crates/update-notice`, at the root: the opt-in update notice (ADR 0017, and ADR 0017 at the root). `src/accessibility.rs`: colour checks (ADR 0021). `src/host_tests.rs`: block-size and sample-rate checks (ADR 0019).
- `crates/presets`: user presets, shared by the family (ADR 0015).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Units (ADRs 0011 and 0020), the Windows wizard (ADR 0010), the macOS package (ADR 0014) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0016) from (root ADR 0015).

## Commands

```sh
cargo test -p gate --lib           # gate behaviour tests on synthetic signals
cargo xtask bundle gate --release  # target/bundled/OpenGate.vst3 and .clap
cargo run --release --bin gate-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP.

## Rules the code depends on

- **Real-time safe `process`:** `Gate::new` allocates the delay lines for the longest lookahead, and nothing on the audio thread allocates after that. The editor's history is only ever `try_lock`ed there.
- **Latency is fixed:** the audio is always delayed by the longest lookahead, and only `activate` calls `set_latency_samples` (ADR 0018). No parameter may change the latency.
- **User presets are files:** they live in the user's Documents folder (`~/Library/Audio/Presets` on macOS) under `Hamelatoire/Open Gate/Presets`, and `user_preset` is a persisted field (`user-preset`, ADR 0015). Keep the plugin name, since it names the folder.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `Mode` variant `#[id]`s, the `advanced_view` persist key (ADR 0012), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AUs' subtype codes (`Gate`, and `Gat3` for the AUv3) and bundle identifiers (ADRs 0011 and 0020), the installer's `AppId` (ADR 0010), the macOS package identifier (ADR 0014) and the Linux package name (ADR 0016).
