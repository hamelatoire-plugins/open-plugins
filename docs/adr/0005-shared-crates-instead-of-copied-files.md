---
status: proposed
---

# Shared crates instead of copied files

Code that two plugins copy becomes one crate under `crates/` that both depend on by path. A file that differed between copies keeps one version, chosen by the tests of every plugin that uses it.

These were identical, byte for byte, across repositories on 2026-12-21:

| Crate | Files today | Used by |
|---|---|---|
| `presets` (built, as the crate `user_presets`) | `user_presets.rs`, and the `Preset` type of each `presets.rs`, with how one is applied and recognised | 26 plugins, from Open Lo-fi |
| `pitch-detect` (built) | `pitch.rs`, `analyzer.rs`, `stretch_fit.rs` | Open Guitar Tuner, Open Bass Pedalboard, Open NAM Player, Open Formant Shifter, Open Pitch to MIDI |
| `nam` (built) | `nam/`, `resample.rs`, and the engines in `engine.rs` | Open NAM Player, Open Bass Pedalboard |
| `convolution` (built) | `convolver.rs`, `ir.rs`, and the `Engine` and `Mailbox` of `engine.rs` | Open NAM Player, Open IR Loader, Open Convolution Reverb, Open Bass Pedalboard |
| `crusher` (built) | `crusher.rs`, `quantize.rs`, `filter.rs` | Open Bitcrusher, Open Bass Pedalboard, Open Lo-fi (the quantizer) |
| `dynamics` (built) | `dynamics/detector.rs`, `dynamics/gain_computer.rs`, the decibel conversions and `coefficient` they use, and the saturation curve of Open Channel Strip's `colour.rs` | Open Compressor, Open Multiband Compressor, Open Channel Strip |
| `pedal-blocks` (built) | `dsp.rs`, the octaver's note tracker, the tremolo's photocell, the phaser's JFET stage, the chorus's bucket brigade and Open Delay's bypass with a tail | Open Bass Pedalboard, Open Amp Drive, Open Octaver, Open Cabinet Simulator, Open Low-End Tools, Open Tremolo (the photocell), Open Phaser (the JFET stage), Open Vibrato (the bucket brigade), Open Drum Synth, Open Delay and Open Reverb (the bypass) |
| `di-preamp` (built) | the DI preamp of `effects.rs` | Open Bass Pedalboard, Open Bass DI Preamp |
| `cabinet` (built) | `cabinet.rs` | Open Cabinet Simulator, Open Bass Pedalboard |
| `crossover` (built) | `crossover.rs` | Open Band Splitter, Open Multiband Compressor, Open Formant Shifter, Open Low-End Tools (the two-way split), Open NAM Player and Open Saturator (`CleanLows`) |
| `hilbert` (built) | `hilbert.rs` | Open Ring Modulator, Open Frequency Shifter |
| `k-weighting` (built) | the loudness filter of `meter.rs` | Open Loudness Meter, Open Limiter, Open Level Rider, Open Compressor |
| `lfo` (built) | `lfo.rs` | Open Chorus, Open Vibrato, Open Flanger, Open Phaser |
| `notes` (built) | `notes.rs` | Open Auto Pitch, Open Pitch to MIDI, Open Pitch Shifter, Open Step Sequencer, Open Formant Shifter |
| `update-notice` (built, as the crate `update_notice`) | `update_check.rs`, and the update menu in each `editor.rs` ([ADR 0017](0017-one-update-notice-for-every-plugin.md)) | the 13 plugins that had it, from Open Bass Pedalboard, then the 23 other released plugins with a window |
| `file-picker` (built, as the crate `file_picker`) | the file dialog and the stepping through a folder in each `editor.rs` | Open IR Loader, Open Convolution Reverb, Open NAM Player, Open Bass Pedalboard, Open Pad Sampler (the stepping), Open Loudness Meter (several files at once) |
| `samples` (built) | `sample.rs`, and the sample table of `kit.rs` | Open Pad Sampler, then Open Step Sequencer ([its ADR 0016](../../plugins/open-step-sequencer/docs/adr/0016-rows-of-steps-that-play-samples.md)), and Open Loudness Meter for reading files of any length |
| `sample-voice` (built) | `voice.rs` | Open Pad Sampler, then Open Step Sequencer |
| `psola` (built) | `psola.rs` | Open Formant Shifter, then Open Pitch Shifter ([its ADR 0015](../../plugins/open-pitch-shifter/docs/adr/0015-following-the-note.md)) |
| `reverb-blocks` (built) | the delay line, allpass and decay gains of Open Reverb's `line.rs` and `reverb.rs` | Open Shimmer Reverb, Open Spring Reverb. Open Reverb still has its own |
| … | the smaller pairs | two plugins each |

More copies differ only a little. Those are merged one at a time, with a listening check, not in the move. These crates needed no listening check:

- `lfo`: the two versions differed only in a comment. Open Auto Filter and Open Tremolo keep their own, different `lfo.rs`.
- `notes`: one version was the other plus `parse_note`, and neither touches audio. Open Formant Shifter's copy had the same code as the crate. Open Guitar Tuner keeps its own, different `notes.rs`.
- `convolution`: the copies of `convolver.rs` and `ir.rs` differed only in comments and a test's file name. `filters.rs` stays in Open IR Loader and Open Convolution Reverb, where the two differ.
- `k-weighting`: the two copies were identical and moved unchanged. Both plugins only measure with it.
- `sample-voice`: it renders what Open Pad Sampler rendered before, bit for bit, over 648 combinations of sample rate, pitch, filter, trim and direction, with chokes, steals and releases.
- `psola`: Open Formant Shifter's file, moved unchanged. The pedalboard and Open Auto Pitch keep their own, different shifters.
- `di-preamp`: the pedalboard renders what it rendered before, bit for bit, over 408 renders: 64 settings of the pedal, each switched while a note plays, and four boards with the other drives, at three sample rates, in mono and stereo.
- the photocell, the JFET stage and the bucket brigade in `pedal-blocks`: the pedalboard renders what it rendered before, bit for bit, over 28 renders of its tremolo, phaser and chorus at two sample rates. Open Vibrato uses the brigade's smoother `process_smooth`. Open Chorus keeps its own brigade, which `process_smooth` could replace with a small change of sound.
- the bypass in `pedal-blocks`: Open Delay renders what it rendered before, bit for bit, over 54 renders of its three modes with the bypass and its trails, at three sample rates.
- `crusher`: `crusher.rs` and `filter.rs` differed by Open Bitcrusher's steep filter, a setting that's off by default. With it off, the crate gives the pedalboard's old output bit for bit.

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
