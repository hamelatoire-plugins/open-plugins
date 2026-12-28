# Open Exciter

A harmonic exciter that leaves the low end alone, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It takes the band above a crossover, adds harmonics to it and mixes them back in. Nothing below the
crossover goes into the shaper, so a bass gets brighter without getting muddy.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Crossover** | 300 Hz to 6 kHz | 1.5 kHz | Only the sound above this makes harmonics |
| **Drive** | 0 to 24 dB | 6 dB | The gain into the shaper |
| **Bias** | 0 to 0.5 | 0 | Makes the shaper lopsided, for even harmonics |
| **Amount** | 0 to 100% | 0% | How much of the harmonics to mix in |
| **Output** | −24 to +6 dB | 0 dB | The output level |

## Good to know

- **Nothing changes until you turn up Amount.** At 0%, with **Output** at 0 dB, the sound passes bit
  for bit.
- The shaper isn't oversampled or anti-aliased, so strong settings can make some aliasing.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p exciter --release
```

This writes `target/bundled/OpenExciter.vst3` and `OpenExciter.clap`. There's also a standalone app:

```sh
cargo run -p exciter --release --bin exciter-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p exciter --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-high-band-parallel-exciter.md`](docs/adr/0001-high-band-parallel-exciter.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
