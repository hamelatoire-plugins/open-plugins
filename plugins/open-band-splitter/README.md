# Open Band Splitter

A three-band splitter with a gain, a solo and a mute for each band, in VST3 and CLAP formats,
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Two Linkwitz-Riley crossovers (24 dB per octave) split the sound into low, mid and high. The plugin
then adds the bands back together. With every gain at 0 dB, the level is the same at every
frequency.

The crossover is [`crates/crossover`](../../crates/crossover), shared with [Open Multiband
Compressor](../open-multiband-compressor).

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Low Crossover** | 20 Hz to 16 kHz | 150 Hz | Where low meets mid |
| **High Crossover** | 20 Hz to 16 kHz | 1.5 kHz | Where mid meets high |
| **Low**, **Mid** and **High Gain** | −60 to +6 dB | 0 dB | The band's level. −60 dB is silent |
| **Low**, **Mid** and **High Solo** | On or off | Off | Plays only the soloed bands, muted or not |
| **Low**, **Mid** and **High Mute** | On or off | Off | Silences the band |
| **Output** | −60 to +6 dB | 0 dB | The level of the sum. −60 dB is silent |

## Good to know

- The crossovers stay at least half an octave apart, whatever the controls say.
- The bands don't have outputs of their own. To process one band, solo it on a copy of the track.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_band_splitter --release
```

This writes `target/bundled/OpenBandSplitter.vst3` and `OpenBandSplitter.clap`. There's also a
standalone app:

```sh
cargo run -p open_band_splitter --release --bin band-splitter-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p open_band_splitter --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-band-splitter-design.md`](docs/adr/0001-band-splitter-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
