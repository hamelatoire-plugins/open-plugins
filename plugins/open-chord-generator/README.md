# Open Chord Generator

A MIDI chord generator for your DAW, in VST3 and CLAP formats (plus Audio Unit on macOS). The lowest key you hold becomes the root of a chord, so a bass note can play its own chord above it.

> **Status:** early. The chord shapes, inversions, octave, channel and MIDI thru work in the host; the editor, the installers and the website come next. See [docs/design.md](docs/design.md).

## What it does

- **Root:** the lowest key held, across all channels. The other keys are ignored, so a bass line can sit under the chord.
- **Quality:** Major, Minor, Dominant 7, Major 7, Minor 7, Sus 2, Sus 4 or Power 5.
- **Inversion:** root position, first or second inversion.
- **Octave:** the chord up or down by up to two octaves.
- **MIDI channel:** the channel the chord goes out on.
- **MIDI thru:** send the incoming notes out too.
- **Bypass:** stop the chord and pass MIDI straight through.

The plugin makes MIDI, not sound. Send its output to a synth or a sampler.

## Build

You need Rust and CMake (for the Audio Unit on macOS). Then:

```sh
cargo test --lib
cargo xtask bundle chord_generator --release
```

This writes `target/bundled/ChordGenerator.vst3` and `ChordGenerator.clap`. Copy them to your plugin folders.

To try it without a DAW:

```sh
cargo run --release --bin chord-generator-standalone -- --backend dummy
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
