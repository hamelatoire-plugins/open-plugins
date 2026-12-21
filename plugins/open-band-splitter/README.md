# Open Band Splitter

A free band splitter and crossover plugin in VST3 and CLAP (plus Audio Unit on macOS, later),
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: skeleton.** The DSP and parameters are in place; the editor is not built yet. See
[ADR 0001](docs/adr/0001-band-splitter-design.md) for the design.

- Three bands from two **Linkwitz-Riley 24 dB/oct** crossovers, 20 Hz to 16 kHz, defaults at
  150 Hz and 1.5 kHz. The bands sum back flat in magnitude at unity.
- Per band: **Gain** (-60 dB, silent, to +6 dB), **Solo** and **Mute**.
- **Output** gain for the summed sound.
- Zero latency. Mono or stereo.

## Building

```sh
cargo test --lib
cargo xtask bundle open_band_splitter --release
```

This writes `target/bundled/OpenBandSplitter.vst3` and `OpenBandSplitter.clap`.

## Licence

GPL-3.0-or-later. See [COPYING](COPYING). `src/crossover.rs` is copied from
[Open Multiband Compressor](https://github.com/hamelatoire-plugins/open-multiband-compressor).
