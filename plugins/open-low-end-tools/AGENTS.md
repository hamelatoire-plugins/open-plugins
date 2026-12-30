# Open Low-End Tools

Four tools for the low end (a rumble filter, a sub generator, harmonics for small speakers and a mono low end) in VST3 and CLAP, plus an Audio Unit on macOS, in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers.

## Commands

```sh
cargo test -p low_end_tools --lib
cargo xtask bundle -p low_end_tools --release  # target/bundled/OpenLowEndTools.vst3 and .clap
cargo run -p low_end_tools --release --bin low-end-tools-standalone -- --input-device ""
```

Listen to changes to the sub and the harmonics on a real bass, and look at changes to the window in a host or the standalone.

## Where things are

- `src/engine.rs`: the four tools in the order they run, their switches' fades, and what the mono sum cancels.
- `src/whole.rs`: the harmonics from the whole low end (ADR 0003), measured in `src/whole_tests.rs`. Its ignored test `listening_files` writes sounds to compare into the folder `LISTEN` names.
- `src/rumble.rs`: the rumble filter and the curve the window draws from it.
- `src/voice.rs`: the note and the sines that follow it. Its tracker is `NoteTracker` in `crates/pedal-blocks`, at the root, shared with Open Octaver and Open Bass Pedalboard: a change there changes their sound too.
- `crates/crossover`, at the root: the split for the mono low end.
- `src/editor.rs`: the window, with the colours and controls of `crates/look` (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws it whole, and saves pictures in the folder `LOOK_PICTURES` names.
- `src/tests.rs`: what each tool does, measured.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit, the Windows and macOS installers and the Linux packages from (the root's ADR 0015).

## Rules the code depends on

- **Every tool off is a bit-exact bypass**, whatever the knobs are at: `every_tool_off_is_a_bit_exact_bypass`. A tool that's off isn't run.
- **The order is fixed:** rumble filter, sub and harmonics, mono low end (ADR 0001), and last the final low cut (ADR 0003). Changing it changes how saved sessions sound.
- **The sub's phase is never set while it sounds**, only pulled: `the_sub_is_a_clean_sine_with_no_clicks`.
- **No latency:** `activate` reports 0 samples. The low end's limiter doesn't look ahead (ADR 0003).
- **The tracked harmonics keep their sound,** whatever the other kind's knobs are at: `the_tracked_harmonics_ignore_the_other_kinds_knobs`.
- **The rumble filter works in `f64`:** at 192 kHz, an `f32` biquad this low is another filter. `the_rumble_filter_is_what_the_graph_draws_at_every_sample_rate`.
- **Saved identities are permanent from the first release** (ADR 0002): the parameter `#[id]`s, `Slope`'s and `HarmonicsFrom`'s variant `#[id]`s, the `user-preset` persist key, `CLAP_ID` and `VST3_CLASS_ID`, and the identities in `packaging.toml`.
