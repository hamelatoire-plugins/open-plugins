---
status: proposed
---

# Shared crates instead of copied files

Code that two plugins copy becomes one crate under `crates/` that both depend on by path. A file that differed between copies keeps one version, chosen by the tests of every plugin that uses it.

These were identical, byte for byte, across repositories on 2026-12-21:

| Crate | Files today | Used by |
|---|---|---|
| `presets` (built, as the crate `user_presets`) | `user_presets.rs` | 26 plugins, from Open Lo-fi |
| `pitch-detect` | `pitch.rs`, `analyzer.rs` | Open Guitar Tuner, Open Bass Pedalboard |
| `nam` | `nam/`, `resample.rs`, `engine.rs` | Open NAM Player, Open Bass Pedalboard |
| `convolution` | `convolver.rs`, `ir.rs`, `filters.rs` | Open NAM Player, Open IR Loader, Open Convolution Reverb, Open Bass Pedalboard |
| `crusher` | `crusher.rs`, `quantize.rs`, `filter.rs` | Open Bitcrusher, Open Bass Pedalboard |
| `dynamics` (built) | `dynamics/detector.rs`, `dynamics/gain_computer.rs`, and the decibel conversions and `coefficient` they use | Open Compressor, Open Multiband Compressor, Open Channel Strip |
| `cabinet` | `cabinet.rs` | Open Cabinet Simulator, Open Bass Pedalboard |
| `crossover` (built) | `crossover.rs` | Open Band Splitter, Open Multiband Compressor |
| `hilbert` (built) | `hilbert.rs` | Open Ring Modulator, Open Frequency Shifter |
| `lfo` (built) | `lfo.rs` | Open Chorus, Open Vibrato, Open Flanger, Open Phaser |
| `notes` (built) | `notes.rs` | Open Auto Pitch, Open Pitch to MIDI, Open Pitch Shifter, Open Step Sequencer |
| … | the smaller pairs | two plugins each |

More copies differ only a little (`dsp.rs` in four plugins). Those are merged one at a time, with a listening check, not in the move. Two crates needed no listening check. The two `lfo.rs` versions differed only in a comment; Open Auto Filter and Open Tremolo keep their own, different `lfo.rs`. One `notes.rs` version was the other plus `parse_note`, and neither touches audio; Open Guitar Tuner keeps its own, different `notes.rs`.

## Rules for a shared crate

- **No `nice-plug` in DSP crates.** A crate that processes audio takes plain `f32` slices and settings, so it builds and tests fast and stays usable outside a plugin. Editor helpers that need egui go in their own crate.
- **Real-time safe:** the same rules as `process`. A crate's tests include its own `never_allocates` check.
- **A change is tested in every plugin that uses it** ([ADR 0009](0009-ci-builds-only-what-a-change-affects.md)). A change that alters the sound of a plugin is a change to that plugin, and gets the listening check its `AGENTS.md` asks for.
- **A crate has no saved identities.** Parameter IDs, persist keys and preset keys belong to plugins.

## Considered Options

- **Move the code into crates during each plugin's move:** fewer steps, but a move that also changes code can't be checked against the old repository's build.
- **One `common` crate:** every plugin would rebuild and retest when anything in it changed.

## Consequences

- "Copied unchanged from …, a fix goes there too" in each plugin's `AGENTS.md` becomes "from `crates/<name>`".
- A plugin's sound can change because a shared crate changed. Its tests catch the level, pitch and stability; the listening check catches the rest.
