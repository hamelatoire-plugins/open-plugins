# Open Phase Alignment

A phase and polarity aligner for two microphones, or a DI and an amp, in VST3 and CLAP formats,
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Two recordings of one source that don't line up can cancel the low end. Put the first on the left
channel (A) and the second on the right (B). Then hold B back, or flip its polarity, until they add
up. You set both by ear for now: the part that finds them for you is written and tested but not
connected.

Stereo only, and the two channels stay apart. The latency is always 10 ms, and the host is told.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Delay** | 0 to 10 ms | 0 ms | How far B is held back behind A, to the nearest sample |
| **Invert B** | On or off | Off | Flips B's polarity |

## Good to know

- Only B can be held back. If A is the late one, swap the channels.
- The plugin doesn't mix the channels. To hear them add up, sum them to mono after it.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p phase_alignment --release
```

This writes `target/bundled/PhaseAlignment.vst3` and `PhaseAlignment.clap`. There's also a
standalone app:

```sh
cargo run -p phase_alignment --release --bin phase-alignment-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p phase_alignment --lib
```

The design, and what's still planned, is in [`docs/design.md`](docs/design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
