# Open SoundFont Player

A MIDI instrument for user-provided SoundFont 2 (`.sf2`) banks. It uses RustySynth for SF2 loading and synthesis, with a bank path and bank/program selection saved in the host state. The first implementation uses the bank's own envelopes and RustySynth's built-in stereo reverb and chorus. Read root ADR 0024 before changing the engine or file-state decisions.

## Commands

```sh
cargo test -p soundfont_player --lib
cargo xtask bundle -p soundfont_player --release
cargo run --release --bin soundfont-player-standalone
```

## Where things are

- `src/loader.rs`: SF2 parsing away from the audio thread and engine handover.
- `src/lib.rs`: saved state, MIDI, audio processing and plugin identities.
- `src/editor.rs`: bank picker, preset list, and the effects and level knobs.
- `src/tests.rs`: the whole plugin on a simulated host, playing `src/test_bank.rs`, a tiny bank made in memory.
- `packaging.toml`: its packages, with saved identities (root ADR 0015).
- `crates/update-notice`, at the root: the opt-in update notice (root ADR 0017).
- The root `convolution::engine::Mailbox` owns the safe handover and retirement of loaded banks.

## Rules

- `process` must not read files, allocate, lock, wait or free a loaded bank.
- Save only the bank path and selected bank/program. Never embed or redistribute a user's SoundFont.
- Keep the CLAP and VST3 identities in `src/lib.rs` unchanged.
- The parameter IDs `volume`, `reverb` and `chorus` are saved. The effects' defaults are RustySynth's own sends ([ADR 0002](docs/adr/0002-reverb-and-chorus-are-midi-sends.md)).
- A replaced or unloaded bank fades out before it goes back to the loader (`another_bank_fades_the_old_one_out_instead_of_cutting_it`).
- A host's reset keeps the selected instrument: the synth forgets it, so `reset` has the next block select it again (`a_reset_keeps_the_selected_instrument`).
- Audio is stereo in this implementation. Separate reverb and chorus outputs and global envelope controls remain open in root ADR 0024.
