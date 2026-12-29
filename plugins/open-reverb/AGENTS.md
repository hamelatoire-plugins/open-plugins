# Open Reverb

An algorithmic stereo reverb (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: 29 modes on three engines (a 16-line feedback delay network, a figure-of-eight plate tank and a gated tap cloud), free or tempo-synced pre-delay, size, decay, damping, diffusion, early/late balance, modulation, low and high cut on the wet signal, freeze, ducking, width, a dry/wet mix, a bypass whose tail can ring out, factory presets and user presets saved as JSON files. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p reverb --lib           # lines, filters, modes, plate and engine tests
cargo xtask bundle reverb --release  # target/bundled/OpenReverb.vst3 and .clap
cargo run --release --bin reverb-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to a mode, the network or the plate on real material too (drums, vocals, guitar, pads): the tests check decay times, levels and stability, not how it sounds.

## Where things are

- `src/space.rs`: the modes, their voicings and groups (ADR 0004), the early reflections (ADR 0005) and the gated cloud's taps (ADR 0011).
- `src/reverb.rs`: the engine: the pre-delay and diffusers (ADRs 0005, 0006), the network (ADR 0003), modulation (ADR 0008), freeze (ADR 0007), the gated cloud, the lo-fi rounding, and the wet filters, ducking, width and mix (ADR 0009).
- `crates/pedal-blocks`, at the root: `Bypass`, the bypass and its tail, shared with Open Delay (ADR 0020).
- `src/plate.rs`: the plate tank (ADR 0010).
- `src/line.rs`: the delay line with Hermite interpolation, the allpass, and the wet filters. `src/sync.rs`: the note lengths and the tempo fallback (ADR 0006).
- `src/presets.rs`: the factory presets (ADR 0016). Choices are stored by index, so reordering the modes means updating its constants.
- `crates/presets`: user presets, shared by the family (ADR 0018). Its `user-preset` persisted field is the name of the last one loaded or saved.
- `src/lib.rs`: parameters, the host tempo and what the editor reads. `src/editor.rs`: the decay display and the window, with every control in one view (the root's ADR 0022): the main controls in one row, and what refines a mode's own character in a slim row under it.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0015), the Windows wizard (ADR 0014), the macOS package (ADR 0017) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0019) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. Every line is allocated in `activate`, for the longest setting.
- **Mix 0 is bit-transparent and there's no latency:** the dry path is never delayed or filtered, only a NaN or infinite sample becomes silence (`mix_zero_is_bit_transparent`, `non_finite_input_is_silence_at_mix_zero`, `the_dry_signal_is_not_delayed`, ADR 0006).
- **The decay knob is the RT60:** line gains come from `line_gain`, the plate's from the same with its measured stretch (`measured_rt60_follows_the_decay`, which covers every mode). Every loop gain stays below 1 except when frozen.
- **Bypassed, the output is the input bit for bit** once the tail has parked, and an old tail is never replayed (`a_bypassed_tail_rings_out_then_parks_into_a_bit_exact_bypass`, `coming_back_from_the_bypass_does_not_replay_the_old_tail`). Trails stays off by default, for saved projects (ADR 0020).
- **Freeze is lossless and bounded:** frozen, the gains are exactly 1, the damping is open and the wander stops, so reads are whole-sample and exact; every state is held within `LIMIT` (`freeze_sustains_without_blowing_up`, `freeze_stays_bounded_with_loud_input_and_every_setting`, ADR 0007).
- **The display matches the sound:** the early reflections, the gated taps, the damping and the decay are drawn from the same functions the engine uses (`early_taps`, `gated_taps`, `Voicing::damping`, `high_decay_s`). Change both together.
- **No NaNs or denormals out:** non-finite input and settings are treated as silence or defaults, and every state is flushed (`no_nans_or_denormals_at_extreme_settings_or_sample_rates`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the mode `#[id]`s in `src/space.rs`, the note lengths' in `src/sync.rs`, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0015), the installer's `AppId` (ADR 0014), the macOS package identifier (ADR 0017) and the Linux package name (ADR 0019). Old sessions hold a persist key `advanced_view`, which is never used again (the root's ADR 0022).
- **Mode names are generic:** describe the sound, never a product or a brand (ADR 0004).
