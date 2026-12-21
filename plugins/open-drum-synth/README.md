# Open Drum Synth

A drum synth instrument in VST3 and CLAP formats (plus Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug). Its drums are synthesised rather than
sampled, one voice for each drum, played from MIDI.

**Status: skeleton.** The plugin builds and the kick plays from MIDI note 36 (C1, as the pad
sampler prints it). The snare, clap, hats, tom, the window and the presets are planned in
[`docs/design.md`](docs/design.md). The plugin has no window yet, so it's driven from the host.

## Building

```sh
cargo xtask bundle drum_synth --release
```

This writes `target/bundled/DrumSynth.vst3` and `DrumSynth.clap`.

```sh
cargo test --lib
```

runs the voice and plugin tests.

## Decisions

Recorded in [`docs/adr/`](docs/adr). Check there before changing how something works. An ADR
marked `proposed` isn't built on `main` yet.

## Licence

GPL-3.0-or-later. See [`COPYING`](COPYING).
