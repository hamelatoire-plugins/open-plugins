# Open Frequency Shifter

A bass-voiced frequency shifter in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug). The lows stay dry, and everything above a
crossover moves by a fixed number of Hz, so the note's fundamental keeps its pitch while the
harmonics above it shift.

**Status: skeleton.** The engine, the parameters and the plugin build and are tested. The editor,
presets, installers and the Audio Unit aren't in yet. See [ADR 0001](docs/adr/0001-frequency-shifter-for-bass.md) for the design and the plan.

- **Crossover** (60 to 400 Hz, default 150 Hz): below it the signal passes dry, from a fourth-order
  Linkwitz-Riley split.
- **Shift** ±500 Hz, with **fine** ±10 Hz on top. Positive moves the highs up.
- **Mix** with the dry input (at 0% the input comes through bit for bit) and **Output** gain.
- No latency.

## Building

```sh
cargo xtask bundle frequency_shifter --release
```

This writes `target/bundled/OpenFrequencyShifter.vst3` and `OpenFrequencyShifter.clap`.

```sh
cargo test --lib
```

runs the tests.

There's also a standalone app:

```sh
cargo run --release --bin frequency-shifter-standalone -- --input-device ""
```

## Licence

GPL-3.0-or-later, see [COPYING](COPYING).
