# Open Amp Drive

An amp-style drive with a tone stack, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui. Ported from the
[Open Bass Pedalboard](https://github.com/hamelatoire-plugins/open-bass-pedalboard)'s amp drive.

Status: a skeleton. It builds, its processing is tested, and it has no editor yet and no
oversampling yet (so the clipper aliases). Not released.

- **Drive** into a biased soft clipper, from 1x to 60x gain.
- **Tight**: cuts bass before the clipper and puts it back after, so the drive flubs less.
- **Blend**: clean bass beside the drive.
- **Tone stack**: bass shelf (80 or 40 Hz), mid peak (500 Hz or 1 kHz), treble shelf (2.5 kHz)
  and presence peak (5 kHz), each ±12 dB, then a speaker-like low-pass at 6 kHz.
- **Level** and an On switch. Off, the sound passes bit-exact.

## Building

```sh
cargo test --lib
cargo xtask bundle open_amp_drive --release
```

Licence: GPL-3.0-or-later.
