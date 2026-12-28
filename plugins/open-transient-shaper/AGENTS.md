# Open Transient Shaper

A level-independent transient shaper plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: Attack and Sustain boost or cut from envelope differences, with no threshold, plus input and output gain, mix, an optional soft clipper, stereo link and optional lookahead. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Layout

- `src/dsp.rs`: the shaper itself, free of the plugin framework, and its tests.
- `src/lib.rs`: parameters and their smoothing, latency reporting, and the history the editor draws.
- `src/editor.rs`: the egui window: knobs, the preset menu, the scrolling waveform, the gain-change lane and the in/out/gain meters.
- `src/presets.rs`: the factory presets and the menu's logic (ADR 0012). A new parameter goes back to its default when a preset is applied; give it a value in the presets that need one, or add it to `KEPT` if presets should leave it alone.
- `crates/presets`: user presets, shared by the family (`docs/adr/0013-user-presets.md`).
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0011), the Windows wizard (ADR 0010), the macOS package (ADR 0013) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0014) from (root ADR 0015).

## Commands

```sh
cargo test -p transient_shaper --lib           # shaper behaviour tests on synthetic signals
cargo xtask bundle transient_shaper --release  # target/bundled/OpenTransientShaper.vst3 and .clap
cargo run --release --bin transient-shaper-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP and the presets.

## Rules the code depends on

- **Real-time safe `process`:** `Shaper::new` allocates the delay lines for the longest lookahead, and nothing on the audio thread allocates after that. The editor's history is only ever `try_lock`ed there.
- **Latency follows Lookahead:** whenever the lookahead in samples changes, `process` calls `latency_changed`, never `set_latency_samples`, which CLAP allows only in `activate` (ADR 0005, `a_latency_change_while_processing_restarts_a_clap_host`). Keep that if the delay changes in any other way.
- **Transparent at the defaults:** with Attack and Sustain at 0 % the gain is exactly 0 dB and the output is bit-identical to the input (ADR 0003); a test checks it.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0011), the installer's `AppId` (ADR 0010), the macOS package identifier (ADR 0013) and the Linux package name (ADR 0014).
