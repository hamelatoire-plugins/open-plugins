# Open Formant Shifter

A formant shifter and harmoniser for bass and other single notes (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. It moves the pitch and the formants apart, adds up to two harmony voices, and keeps the low end dry. It's unreleased. `README.md` covers the features and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. ADR 0015 is the engine; ADRs 0003 to 0005 are the granular engine it replaced. ADR numbers 0007 and 0008 are unused.

## Commands

```sh
cargo test -p formant_shifter --lib                    # engine tests on synthetic notes and noise
cargo xtask bundle -p formant_shifter --release        # target/bundled/FormantShifter.vst3 and .clap
cargo run -p formant_shifter --release --bin formant-shifter-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone, since the tests only cover the processing. Listen to changes to the engine on a real bass and a voice too, attacks and slides included: the tests check pitch, envelope and level, not how natural it sounds.

## Where things are

- `crates/psola`, at the root and shared with Open Pitch Shifter: the pitch tracking, the marks and the grains, for the lead and the voices (ADR 0015). `src/engine.rs`: the crossover, the voices' levels and pans, the scale snap and the mix around it. `src/scale.rs`: the scales.
- `crates/crossover` and `crates/pitch-detect`, at the root: the low end's crossover and the pitch detector, shared with other plugins.
- `src/lib.rs`: parameters, MIDI control (ADR 0006), latency reporting and what the editor reads. `src/editor.rs`: the window. `src/presets.rs`: the factory presets (ADR 0011).
- `crates/presets`, at the root: user presets as JSON files (ADR 0013). `crates/notes`: note names.
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `site/`: the website, with no download, since there is no release.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0010), the Windows wizard (ADR 0009), the macOS package (ADR 0012) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0014) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate every buffer in `Psola::new` and `Engine::new`, and never lock on the audio thread. `processing_never_allocates` and the conformance test check it.
- **The latency is two periods of the lowest note tracked, and nothing changes it** (ADR 0015). A grain may never read a sample that hasn't arrived; changing how far marks are apart, where grains start or how long they are means checking that bound.
- **Neutral settings pass any input through,** with the crossover's phase shift only: `neutral_settings_pass_any_input_through`. The fades of neighbouring marks must sum to one.
- **The pitch and the formants don't touch each other:** `formants_move_and_the_pitch_stays` and `the_pitch_moves_and_the_formants_stay`.
- **Nothing shifted reaches under the crossover while the low end is kept dry:** `low_band_is_the_dry_input` and `harmony_stays_above_the_crossover`.
- **Saved identities are permanent from the first release:** the parameter `#[id]`s and the voices' `id_prefix`es (`the_parameter_ids_are_the_ones_the_docs_list`), the `user-preset` persisted field, `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifiers (ADR 0010), the installer's `AppId` (ADR 0009), the macOS package identifier (ADR 0012) and the Linux package name (ADR 0014).
- **`Plugin::NAME` names the user presets' folder** (ADR 0013), so changing it loses them.
