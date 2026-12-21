# Open Clipper

A soft and hard clipper plugin (VST3 and CLAP) in Rust, built with nice-plug. Status: skeleton. The DSP and parameters are in; the editor, the installers and the CI workflow are not yet.

## What it does

- **Drive**: 0 to 36 dB into the curve.
- **Shape**: *Soft* (`tanh`, rounds the peaks off and never reaches the rail) or *Hard* (a clamp at the ceiling, flat tops and sharp corners).
- **Ceiling**: -24 to 0 dB output level of the clipped signal.
- **Mix**: dry to clipped. The dry path is delayed to match the oversampler, so a partial mix is comb-free.

The curve runs at 2x, so the harmonics it makes above Nyquist fold back less. The plugin reports a fixed latency of 3 samples.

## Build

```sh
cargo test --lib
cargo xtask bundle clipper --release
```

The bundles land in `target/bundled/`.

## Licence

GPL-3.0-or-later. See `COPYING`.
