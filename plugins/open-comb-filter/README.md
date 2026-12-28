# Open Comb Filter

A comb filter and resonator for bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

A delay as long as one cycle of a note feeds back on itself, so that note and its harmonics ring.
The dry sound is mixed in, which keeps the fundamental solid.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Note** | 28 to 64 | 28 | The note that rings, as a MIDI note number. 28 is a low E, about 41 Hz |
| **Fine** | −50 to +50 cents | 0 | Fine tuning |
| **Feedback** | −98 to +98% | 70% | How long it rings. Below zero, the sound is hollow |
| **Damping** | 200 Hz to 20 kHz | 8 kHz | Takes the top off the ring. Lower dies away faster |
| **Mix** | 0 to 100% | 50% | The ring against the dry sound |
| **Output** | −24 to +6 dB | 0 dB | The output level |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p comb-filter --release
```

This writes `target/bundled/OpenCombFilter.vst3` and `OpenCombFilter.clap`. There's also a
standalone app:

```sh
cargo run -p comb-filter --release --bin comb-filter-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p comb-filter --lib
```

The design, and what's still planned, is in [`docs/design.md`](docs/design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
