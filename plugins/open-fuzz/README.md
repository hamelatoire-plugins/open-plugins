# Open Fuzz

A bass fuzz whose bias sags with the note, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

A transistor-style clipper, soft on one side and hard on the other. A loud note shifts its bias and
a fading note lets it recover, which gives the sputter. The clean lows can stay underneath. It's
ported from [Open Bass Pedalboard](../open-bass-pedalboard).

Mono or stereo. The latency is always 3 samples, on or off, and the host is told.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Fuzz On** | On or off | Off | Fades in and out. Off, the sound passes unchanged, 3 samples late |
| **Fuzz** | 0 to 100% | 50% | The gain into the clipper |
| **Tone** | 0 to 100% | 50% | A low-pass on the fuzz, from 500 Hz to 8 kHz |
| **Blend** | 0 to 100% | 50% | The clean sound below 250 Hz, under the fuzz |
| **Bias** | 0 to 100% | 100% | How far a note's level sags the bias |
| **Level** | −24 to +12 dB | 0 dB | The level of the fuzz. The clean lows don't follow it |

## Good to know

- The fuzz is **off** when you load it. Turn on **Fuzz On** first.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_fuzz --release
```

This writes `target/bundled/OpenFuzz.vst3` and `OpenFuzz.clap`. There's also a standalone app:

```sh
cargo run -p open_fuzz --release --bin fuzz-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p open_fuzz --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-fuzz-from-open-bass-pedalboard.md`](docs/adr/0001-fuzz-from-open-bass-pedalboard.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
