# Open Bass DI Preamp

A bass DI preamp (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: Open Bass Pedalboard's DI preamp pedal as a plugin of its own, with a mid that sweeps. It's unreleased. `README.md` covers the features and how to build it. Read the ADR in `docs/adr/` before changing what it covers.

## Commands

```sh
cargo test -p open_bass_di_preamp --lib
cargo xtask bundle -p open_bass_di_preamp --release      # target/bundled/OpenBassDIPreamp.vst3 and .clap
cargo run -p open_bass_di_preamp --release --bin bass-di-preamp-standalone -- --input-device ""
```

## Where things are

- `crates/di-preamp`, at the root: the preamp, shared with Open Bass Pedalboard. A change there changes the pedal's sound too.
- `src/engine.rs`: the preamp with its changes made smooth: when the tone bands are recalculated, and the crossfade for the two choices that jump (ADR 0001).
- `src/lib.rs`: parameters and what the editor reads. `src/presets.rs`: the factory presets. `src/editor.rs`: the window.
- `crates/look` and `crates/presets`, at the root: the window's look and the user presets. `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit, the Windows and macOS installers and the Linux packages from (the root's ADR 0015).

## Rules the code depends on

- **At the pedal's settings it sounds like the pedal,** sample for sample: `it_sounds_exactly_like_the_pedalboards_preamp`.
- **The voicing and the low cut are changed on a copy that fades in,** never on the preamp that plays: `switches_and_the_bypass_fade_instead_of_clicking`.
- **No latency:** the clipper is anti-aliased without oversampling.
- **Bypassed, the bass passes bit for bit:** `off_is_a_bit_exact_bypass_once_faded`.
- **The defaults and every factory preset are within 1 dB of the bass they're given:** `the_defaults_and_every_preset_are_about_as_loud_as_the_bass_they_are_given`. A changed preset needs its level set again.
- **Saved identities are permanent from the first release:** ADR 0002 lists them.
- **Voiced for bass:** keep the low end solid. The tests check level, harmonics and clicks, not how it feels: listen on a real bass.
