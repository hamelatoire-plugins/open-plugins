# Open Saturator

A saturation and distortion plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p saturator --lib           # curve formulas and symmetry, oversampling latency and aliasing, DC filter, auto gain, clean lows, presets, user presets
cargo xtask bundle saturator --release  # target/bundled/<name>.vst3 and .clap
cargo run --release --bin saturator-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the DSP.

## Where things are

- `src/dsp/curves.rs`: the six transfer curves (ADR 0003).
- `src/dsp/oversampling.rs`: the half-band FIR cascade and its exact latency (ADR 0004).
- `src/dsp/filters.rs`: the emphasis tilt (ADR 0005) and the DC blocker.
- `src/dsp/saturator.rs`: the whole signal path, the curve crossfade, the auto gain and the harmonics the editor shows (ADR 0006). It has no dependency on nice-plug, so the tests drive it directly.
- `CleanLows` in `crates/crossover`, at the root: the split that lets the lows skip the curve, shared with Open NAM Player (ADR 0016).
- `src/presets.rs`: the factory presets and what they keep (ADR 0011).
- `crates/presets`: user presets, shared by the family (ADR 0014).
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0015) from (root ADR 0015).
- `src/lib.rs`: parameters, smoothing, latency reporting and the preset tests. `src/editor.rs`: the transfer curve, harmonics view, meters and controls, with every control in one view (the root's ADR 0022).
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.

## Rules the code depends on

- **Real-time safe `process`:** allocate every buffer in `activate()` (the oversampler keeps room for every factor).
- **Smooth changes:** continuous parameters go through nice-plug's smoothers; the curve, the DC filter and the auto gain are crossfaded or glided in `Saturator`. Don't switch any of them abruptly.
- **Clean lows off is the old sound, bit for bit** (`with_the_clean_lows_off_the_sound_is_bit_for_bit_the_old_one`, ADR 0016). On, the lows, the rest and the dry signal stay in phase (`the_clean_lows_line_up_with_the_rest_and_the_dry_signal`).
- **Latency matches the filters:** `Oversampler::latency_for` is derived from the tap counts, the plugin reports it, and the dry path is delayed by it. A change in `process` goes through `latency_changed`, since CLAP allows `set_latency_samples` only in `activate` (`a_latency_change_while_processing_restarts_a_clap_host`). The tests pin the values (0, 39, 45, 48); change them with the filters, never by hand.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the `CurveType` and `OversamplingFactor` variant `#[id]`s, the `user-preset` persist key (ADR 0014), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0015). Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
