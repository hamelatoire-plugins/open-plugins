# Open Polysynth

A free, open-source polysynth plugin (VST3 and CLAP, plus an Audio Unit on macOS, to follow) written in Rust with nice-plug.

## Status

This is the first skeleton. It has an eight-voice engine with three oscillators (sine, saw, square), a resonant low-pass filter and an ADSR, and it has no editor yet: the host's generic controls are the only interface. The design, its scope and what is left out are in [docs/adr/0001-design.md](docs/adr/0001-design.md).

## Build

```sh
cargo test --lib
cargo xtask bundle polysynth --release
```

The bundles land in `target/bundled/`: `OpenPolysynth.vst3` and `OpenPolysynth.clap`.

To try it without a host:

```sh
cargo run --release --bin polysynth-standalone
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
