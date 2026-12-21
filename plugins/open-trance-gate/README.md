# Open Trance Gate

A tempo-synced trance gate for bass in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug). It chops the level of the sound into a
16-step pattern per bar, locked to the host's tempo, with smoothed edges so the gate chops
rather than clicks.

**Status: early skeleton.** The gate's pattern, smoothing and depth work and are tested. The
editor, the pattern choice, the clean-low blend and the slicer are not built yet. The design
and the open questions are in [`docs/adr/0001-trance-gate-design.md`](docs/adr/0001-trance-gate-design.md).

## Building

```sh
cargo test --lib
cargo xtask bundle trance-gate --release
```

This writes `target/bundled/OpenTranceGate.vst3` and `OpenTranceGate.clap`.

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
