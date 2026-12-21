# Open Tilt EQ

A tilt EQ and a passive-style boost-and-cut EQ for bass, in VST3 and CLAP formats, written in
Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug). This repository is the skeleton:
the DSP and the parameters are in place and tested, and the editor is still to come.

## The two sections

- **Tilt:** a low shelf and a high shelf meet at a pivot frequency. Positive tilt lifts the highs
  and cuts the lows by the same amount, and negative does the reverse. The pivot stays where it is.
- **Passive:** one band with a boost and a cut at the same frequency. The boost is a low shelf
  and the cut is a bell at that frequency, so the band lifts the deep lows and dips just above.

Both sections are off when the plugin is loaded. Off, the plugin is a bit-exact bypass.

## Building

```sh
cargo test --lib
cargo xtask bundle tilt_eq --release
```

This writes `target/bundled/TiltEQ.vst3` and `TiltEQ.clap`.

Decisions are recorded in [`docs/adr/`](docs/adr). An ADR marked `proposed` isn't built on `main`.

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
