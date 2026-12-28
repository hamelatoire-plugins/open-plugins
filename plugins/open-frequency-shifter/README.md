# Open Frequency Shifter

A frequency shifter for bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Everything above a crossover moves by a fixed number of hertz, and the lows stay dry. The harmonics
drift away from the note, for a metallic or beating sound, while the low end keeps its pitch.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Shift** | −500 to +500 Hz | 0 Hz | How far the highs move, up or down |
| **Fine** | −10 to +10 Hz | 0 Hz | Adds to **Shift** |
| **Lows below** | 60 to 400 Hz | 150 Hz | The crossover. The sound below it isn't shifted |
| **Mix** | 0 to 100% | 100% | The shifted sound against the dry one |
| **Output** | −24 to +12 dB | 0 dB | The output level |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p frequency_shifter --release
```

This writes `target/bundled/OpenFrequencyShifter.vst3` and `OpenFrequencyShifter.clap`. There's also
a standalone app:

```sh
cargo run -p frequency_shifter --release --bin frequency-shifter-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p frequency_shifter --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-frequency-shifter-for-bass.md`](docs/adr/0001-frequency-shifter-for-bass.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
