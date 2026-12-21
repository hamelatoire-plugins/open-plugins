# Open Arpeggiator

A MIDI arpeggiator synced to your DAW, in VST3 and CLAP formats (plus Audio Unit on macOS, to come), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

> **Status: skeleton.** The plugin builds and tracks the keys you hold, but does not yet send any notes. The design is in [`docs/adr/0001-arpeggiator-design.md`](docs/adr/0001-arpeggiator-design.md).

Planned: Up, Down, Up-down, As played and Random directions; 1 to 4 octaves; a Gate for the note length; Rate from 1/4 to 1/32 (straight, triplet or dotted) following the host's transport; a Seed for the random order; MIDI thru and MIDI channel.

## Building

```sh
cargo test --lib
cargo xtask bundle arpeggiator --release
```

This writes `target/bundled/Arpeggiator.vst3` and `Arpeggiator.clap`.

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
