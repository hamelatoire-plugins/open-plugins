# Open Pad Sampler

A 16-pad sampler instrument (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui: four banks of pads, samples embedded in the project, per-pad tune, filter, ADSR, trim, reverse, choke groups, 16 levels, slicing, kits and multi-out. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built. Don't use another sampler's brand, names or look in code, docs or UI: describe it generically.

## Commands

```sh
cargo test -p pad_sampler --lib           # voice, choke, envelope, trim, kit and state tests
cargo xtask bundle pad_sampler --release  # target/bundled/OpenPadSampler.vst3 and .clap
cargo run --release --bin pad-sampler-standalone
```

Check changes to the editor in a host or the standalone, since the tests cover the engine, the state and only some of the window. Listen to changes to the voices, the filter or the declicking with real drum hits and loops: the tests check values and continuity, not how it sounds.

## Where things are

- `src/pad.rs`: a pad's settings as atomics (`pad_fields!`), their ranges, the velocity law and velocity to filter (ADR 0003, ADR 0018).
- `crates/samples`, at the root: decoding WAV, AIFF and FLAC with symphonia, keeping the original bytes (ADR 0004), and the sample table the audio thread copies (ADR 0005).
- `src/kit.rs`: the 64 pads and their samples, 16 levels, the saved state and kit folders (ADR 0007).
- `crates/sample-voice`, at the root: one voice: ADSR, filter, pitch and filter envelopes (ADR 0018), Hermite playback, trim, reverse and the fade-out. `src/voice.rs`: the pad, note and choke group a voice belongs to. `src/engine.rs`: voice allocation, choke, stealing, buses (ADR 0006, ADR 0009).
- `src/chop.rs`: slicing (ADR 0008). `src/wave.rs`: the waveform's zoom, and the levels it draws. `src/lib.rs`: parameters, MIDI and the audio layouts. `src/editor.rs`: the window, with a simple and an advanced view (ADR 0019); samples load from file dialogs (ADR 0014).
- `src/presets.rs`: the factory pad presets. `src/user_presets.rs`: user presets as JSON files and the menu (ADR 0015), a version of this plugin's own, not the family's shared copy. A preset never changes a pad's note, trim or output.
- `crates/update-notice`, at the root: the opt-in update notice (the root's ADR 0017).
- `crates/look`, at the root: the window's colours and controls, shared with other plugins (the root's ADR 0018). `every_control_is_reached_from_the_keyboard_at_the_smallest_size` draws the whole window, and saves a picture of it in the folder `LOOK_PICTURES` names.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit (ADR 0013), the Windows wizard (ADR 0012), the macOS package (ADR 0016) and the Linux packages (.deb, .rpm and Arch, system-wide, ADR 0017) from (root ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing and never wait for a lock on the audio thread. Samples are decoded elsewhere and handed over through `Kit::sync`; a sample taken off a pad stays on the table's retired list until nobody else holds it, so the audio thread never frees one (ADR 0005).
- **Choke and steal fade out:** a voice never stops dead while it's sounding (`a_choke_group_cuts_the_others_smoothly`, `steals_the_oldest_voice_with_a_fade`).
- **Saved identities are permanent:** hosts and projects save the parameter `#[id]`s, the `kit` and `advanced_view` persist keys (ADR 0019) and the field names of `PadValues`, `SavedKit` and `SavedSample`, the user presets' `format` and file layout (ADR 0015), the enum variant names serde writes (`PlayMode`, `FilterMode`, `LevelsMode`), `CLAP_ID`, `VST3_CLASS_ID`, and in `packaging.toml` the AU's codes and identifier (ADR 0013), the installer's `AppId` (ADR 0012), the macOS package identifier (ADR 0016) and the Linux package name (ADR 0017). A new saved field needs a serde default.
