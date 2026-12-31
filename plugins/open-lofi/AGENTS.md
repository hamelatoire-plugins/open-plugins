# Open Lo-fi

An all-in-one lo-fi effect plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: seven switchable modules (Wobble, Saturate, Wear, Degrade, Noise, Tone, Space) in a fixed chain, a Lo-fi macro that scales their amounts, dry/wet mix, output, and 25 factory presets. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p lofi --lib           # module, chain, parameter, preset and user-preset tests
cargo xtask bundle lofi --release  # target/bundled/OpenLofi.vst3 and .clap
cargo run --release --bin lofi-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing and the parameters. Listen to changes to any module or preset on real material too (drums, keys, vocals, full mixes): the tests check transparency, bounds and stability, not how it sounds.

## Where things are

- `src/dsp/`: the processing, free of nice-plug's plugin API.
  - `engine.rs`: the chain, the module fades, the dry delay and the latency (ADR 0003).
  - `wobble.rs` (ADR 0005), `saturate.rs` (ADR 0008) with its other kinds in `distortion.rs` (ADR 0021), `wear.rs` (ADR 0018), `degrade.rs` (ADR 0007), `noise.rs` (ADR 0006, ADR 0020; `record.rs` is its record and `radio.rs` its radio), `tone.rs` and `space.rs` (ADR 0009): one module each.
  - `movement.rs`: the random movement behind the Drift knobs of Saturate, Degrade, Noise, Tone and Space (ADR 0019). How far it moves each setting is in the `drifted` function of the module's settings.
  - `delay.rs` (Open Chorus's Hermite delay line, plus a whole-sample delay), `oversampling.rs` (Open Saturator's, with both channels side by side, ADR 0008), `filters.rs` (state-variable cuts and the tilt), `memo.rs` (keeps a costly result until its settings move, ADR 0003).
  - Degrade's quantizer and the noise source are `crates/crusher`, at the root, shared with Open Bitcrusher (ADR 0007).
- `src/lib.rs`: parameters, the macro scaling (ADR 0004), the latency report and what the editor reads. `src/presets.rs`: the factory presets (ADR 0010). `crates/presets`: user presets, shared by the family (ADR 0016). `src/editor.rs`: the window. `src/tests.rs`: tests across the whole chain and the parameters.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0014), the Windows wizard (ADR 0013), the macOS package (ADR 0015) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0017) from (root ADR 0015).

## Rules the code depends on

- **Off and zero are bit-transparent:** a module that's off or at zero amount is skipped, and the dry signal and Saturate's bypass are delayed by exactly the reported latency, so the chain is then a pure delay (`every_module_off_is_a_pure_delay` and the tests beside it). Don't add processing outside a module's fade.
- **The latency only changes with the oversampling:** it's the wobble's centre plus the oversampler's round trip (ADR 0003). Report any change in `process` through `latency_changed`: CLAP allows `set_latency_samples` only in `activate` (`a_latency_change_while_processing_restarts_a_clap_host`).
- **No NaNs or denormals out:** non-finite input is treated as silence and filter, delay and room states are flushed (`no_nans_or_denormals_even_at_the_extremes`, `non_finite_input_is_treated_as_silence`).
- **The first five presets keep their sound:** new ones go after them, beside the others of their target (ADR 0010, `first_presets` in the tests).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0014), the installer's `AppId` (ADR 0013), the macOS package identifier (ADR 0015) and the Linux package name (ADR 0017). Presets refer to parameters by ID too.
- **The wear is off by default, and random from fixed seeds:** projects and presets from before it have no wear, and the same settings give the same wear after every reset (`the_wear_is_off_by_default_and_in_every_preset_from_before_it`, `the_same_settings_give_the_same_wear_after_a_reset`).
- **The drifts are zero by default, and zero changes nothing:** projects and presets from before them load without any, and a drift never takes a setting past its knob's range (`the_drifts_are_zero_by_default_and_in_every_preset_from_before_them`, `a_drift_of_zero_changes_no_setting`, `the_drift_moves_each_setting_by_a_bounded_amount`).
- **The original noise stays as it was:** the kinds and knobs that came after it are off by default, and are skipped then (`the_original_noise_is_what_it_was_before_the_kinds`). The record stays as it was too (`the_record_is_what_it_was_before_the_radio`). A new kind goes at the end of `NoiseKindParam` (ADR 0020, `each_kind_of_noise_keeps_its_place_and_its_id`).
- **Saturate distorts like tape by default,** the only kind before ADR 0021, and new kinds go at the end of `Kind` and `DistortionParam` (`the_distortion_is_the_tape_by_default_and_in_every_preset_from_before_the_others`). Each is about as loud as the tape (`every_kind_is_about_as_loud_as_the_tape`).
- **User presets stay off the audio thread:** all preset file access is in the editor (ADR 0016). Loading goes through `GuiContext` and leaves `presets::KEPT` alone, like the factory presets.
- **Generic names only:** module, preset and parameter names describe the sound (Cassette, Old Radio), never a product or brand.
