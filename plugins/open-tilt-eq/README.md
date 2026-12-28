# Open Tilt EQ

A tilt EQ and a passive-style EQ for bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

- **Tilt** turns the whole sound around a pivot: lift the highs and the lows drop by the same
  amount, or the reverse.
- **Passive** boosts and cuts at one frequency at the same time. The boost is a low shelf and the
  cut a wide bell, so together they lift the deep lows and dip around the frequency you choose.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Tilt On** | On or off | Off | Turns the tilt on |
| **Tilt** | −6 to +6 dB | 0 dB | The difference between highs and lows. +6 dB is 3 dB more highs and 3 dB fewer lows |
| **Tilt Pivot** | 100 Hz to 5 kHz | 500 Hz | The frequency it turns around |
| **Passive On** | On or off | Off | Turns the passive section on |
| **Passive Frequency** | 20 to 400 Hz | 80 Hz | The frequency of both the boost and the cut |
| **Passive Boost** | 0 to 12 dB | 0 dB | The low shelf |
| **Passive Cut** | 0 to 12 dB | 0 dB | The bell |

## Good to know

- Both sections are **off** when you load it. With both off, the sound passes bit for bit.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p tilt_eq --release
```

This writes `target/bundled/TiltEQ.vst3` and `TiltEQ.clap`. There's also a standalone app:

```sh
cargo run -p tilt_eq --release --bin tilt-eq-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p tilt_eq --lib
```

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
