# Open Phase Alignment

A phase and polarity alignment plugin for two mics or a DI and an amp, in VST3 and CLAP formats
(plus Audio Unit on macOS, to come), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug). Work in progress.

Two signals of the same source that don't line up cancel or double the low end. Put the first
on the left and the second on the right, and this plugin lines them up in time and polarity so
they add up.

## Status

The skeleton: channel B held back behind channel A by a set delay (up to 10 ms), a polarity
switch on B, and a constant latency. The lag and polarity estimate in `src/alignment.rs` is
tested but not yet wired to the plugin. The design, and what's still open, is in
[`docs/design.md`](docs/design.md).

## Building

```sh
cargo test --lib
cargo xtask bundle phase_alignment --release
```

The bundles go to `target/bundled/`. Licence: GPL-3.0-or-later (see [COPYING](COPYING)).
