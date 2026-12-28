# Open Octaver

A bass octaver, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It adds a note one octave down, two octaves down and one octave up. The tracking ignores a pick
click or a strong second harmonic, which would make the octave jump, and a gate closes the lower
octaves when the note has gone. It's the octaver from [Open Bass
Pedalboard](../open-bass-pedalboard).

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **On** | On or off | On | Off, the sound passes bit for bit |
| **Octave down** | 0 to 100% | 70% | The note one octave down |
| **Two octaves down** | 0 to 100% | 0% | The note two octaves down |
| **Octave up** | 0 to 100% | 0% | The note one octave up |
| **Dry** | 0 to 100% | 100% | The note you play |

## Good to know

- The lower octaves follow one note at a time: on a chord, they're built to follow the lowest.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p octaver --release
```

This writes `target/bundled/OpenOctaver.vst3` and `OpenOctaver.clap`. There's also a standalone app:

```sh
cargo run -p octaver --release --bin octaver-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p octaver --lib
```

The design, and what's still planned, is in
[`docs/adr/0030-octaver-tracking-research.md`](docs/adr/0030-octaver-tracking-research.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
