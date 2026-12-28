# Tap Tempo Clock

A tap tempo that sends MIDI clock, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

**It doesn't send a clock yet, and there's nothing to tap.** The sound passes through unchanged. The
code that turns taps into a tempo, and a tempo into clock pulses, is written and tested but not
connected.

Stereo only. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Tempo** | 30 to 300 BPM | 120 BPM | Does nothing yet |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p tap_tempo_clock --release
```

This writes `target/bundled/Tap Tempo Clock.vst3` and `Tap Tempo Clock.clap`. There's also a
standalone app:

```sh
cargo run -p tap_tempo_clock --release --bin tap-tempo-clock-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p tap_tempo_clock --lib
```

The design, and what's still planned, is in [`docs/adr/0001-design.md`](docs/adr/0001-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
