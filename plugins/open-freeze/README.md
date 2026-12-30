# Open Freeze

A freeze for bass that holds the note you're playing, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls
can still change.

![The window: the held loop with its note, and the controls](docs/screenshots/plugin.png)

## What it does

Switch it on and it loops about a quarter of a second of what you just played, so you can play over
it. It finds the note's cycle, from 25 to 400 Hz, and loops a whole number of cycles, so a held note
doesn't ripple. An octave layer can play the same loop an octave down or up. It's ported from [Open
Bass Pedalboard](../open-bass-pedalboard).

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Freeze** | On or off | Off | Holds the sound |
| **Freeze level** | 0 to 100% | 80% | The level of the held sound |
| **Freeze dry** | 0 to 100% | 100% | The level of what you play over it |
| **Freeze swell** | 10 ms to 2 s | 300 ms | How long the held sound takes to swell in |
| **Freeze octave** | 0 to 100% | 0% | The level of the octave layer |
| **Freeze octave up** | On or off | Off | Plays the layer an octave up instead of down |

## The window

While Freeze is off, the graph is the last quarter of a second it heard. While it's on, it's the loop,
with the note it found and a line at each of its cycles. The white line is where the held sound is
playing, and the amber one the octave layer.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p freeze --release
```

This writes `target/bundled/OpenFreeze.vst3` and `OpenFreeze.clap`. There's also a standalone app:

```sh
cargo run -p freeze --release --bin freeze-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p freeze --lib
```

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
