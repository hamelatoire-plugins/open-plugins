# Open Delay

A delay plugin (VST3 and CLAP, plus Audio Units, AUv2 and AUv3, on macOS) in Rust, built with nice-plug and egui: free or tempo-synced times, stereo, ping-pong and dual modes, low cut, high cut, tape wow, flutter and saturation and a bucket-brigade voicing in the feedback loop, time modulation, ducking, width, a dry/wet mix, a bypass with trails and factory presets. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p delay --lib           # delay line, filters, tape, note lengths, engine and host tests
cargo xtask bundle delay --release  # target/bundled/OpenDelay.vst3 and .clap
cargo run --release --bin delay-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the loop, the tape or the crossfade on real material too (guitar, vocals, drums, synths): the tests check timing, levels and stability, not how it sounds.

## Where things are

- `src/line.rs`: the delay line with Hermite interpolation (ADR 0003), and the loop's low-cut and high-cut filters.
- `src/sync.rs`: the note lengths and the tempo fallback (ADR 0004).
- `src/tape.rs`: wow and flutter, and the saturation (ADR 0006).
- `src/echo.rs`: the engine: the crossfading taps (ADR 0005), the loop (ADR 0006), the three modes (ADR 0007), ducking, width and mix (ADR 0008), and `echo_taps`, the echoes the editor draws.
- `crates/pedal-blocks`, at the root: `Bypass`, the bypass and its trail, shared with Open Reverb (ADR 0023).
- `src/analogue.rs`: the bucket brigade (ADR 0022).
- `src/host_tests.rs`: block-size, latency and saved-id checks (ADR 0019).
- `crates/update-notice`, at the root: the opt-in update notice (ADR 0018, and ADR 0017 at the root). `src/accessibility.rs`: contrast checks (ADR 0021).
- `src/presets.rs`: the factory presets (ADR 0014). A new parameter goes back to its default in every preset that doesn't name it; Mix, Output, Trails and Bypass are never set by a preset.
- `crates/presets`: user presets, shared by the family (ADR 0016).
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Units (ADR 0012, ADR 0020), the Windows wizard (ADR 0011), the macOS package (ADR 0015) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0017) from (root ADR 0015).
- `src/lib.rs`: parameters, the host tempo and what the editor reads. `src/editor.rs`: the window, with every control in one view (the root's ADR 0022): the time, feedback and output in the main row, and what's off by default in a slim row under it.
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. The delay lines are allocated in `activate`.
- **Mix 0 is bit-transparent and there's no latency:** the dry path is never delayed or filtered (`mix_zero_is_bit_transparent`, `the_dry_signal_is_not_delayed`, ADR 0004).
- **The display matches the sound:** `echo_taps` and the engine must agree (`impulse_responses_match_the_drawn_taps`). Change both together.
- **No NaNs or denormals out:** non-finite input is treated as silence, states and the loop are flushed, feedback is capped at 95% and the saturation never adds gain (`no_nans_or_denormals_at_extreme_settings`, `stable_at_max_feedback`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s (modes in `src/lib.rs`, note lengths in `src/sync.rs`), the `user-preset` persist key (ADR 0016), the user preset file's `format` and `plugin` fields (ADR 0016), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's and AUv3's codes and identifiers (ADR 0012, ADR 0020), the installer's `AppId` (ADR 0011), the macOS package identifier (ADR 0015) and the Linux package name (ADR 0017). Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
