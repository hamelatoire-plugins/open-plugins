# Open Exciter

A harmonic exciter in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug). It adds brightness above a crossover and
leaves the low end alone, so it works on a bass without muddying the bass fundamental.

The design is in [ADR 0001](docs/adr/0001-high-band-parallel-exciter.md).

- **Crossover** (300 Hz to 6 kHz): below it nothing is generated.
- **Drive**: how hard the band above the crossover is pushed into the shaper.
- **Bias**: makes the shaper lopsided, for even harmonics.
- **Amount**: how much of the generated harmonics are mixed back in. At zero the plugin is a bit-exact bypass.
- **Output**: output gain.

## Status

An early skeleton: the signal path and its tests, no editor yet. Check it in a host before
using it, and listen on a real bass.

## Build

```sh
cargo test --lib                                # the exciter's tests
cargo xtask bundle exciter --release            # VST3 and CLAP in target/bundled/
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
