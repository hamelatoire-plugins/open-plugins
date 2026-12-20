# Open Vocoder

A bass vocoder plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui.

**Status: skeleton.** The repository builds a plugin with its mix and output parameters; the vocoder engine is not built yet. The design is in [`docs/adr/0001-bass-vocoder-design.md`](docs/adr/0001-bass-vocoder-design.md) (proposed).

## Planned

- A 16-band filterbank, 100 Hz to 8 kHz, imposing the bass's envelope on an internal carrier.
- Clean lows: the fundamental below a crossover is kept from the input, so the low end stays solid.
- Carrier: saw, noise, or both, at a set pitch from 40 to 400 Hz.
- No latency; mix 0 is bit-transparent.

## Build

```sh
cargo test --lib
cargo xtask bundle vocoder --release   # target/bundled/OpenVocoder.vst3 and .clap
```

Licence: GPL-3.0-or-later (see [COPYING](COPYING)).
