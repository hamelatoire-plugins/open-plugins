# Open Clipper

A soft and hard clipper, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It pushes the sound into a curve that flattens its peaks. The curve runs at twice the sample rate,
so fewer of its harmonics fold back.

Mono or stereo. The latency is always 3 samples, and the host is told. The dry sound in **Mix** is
delayed to match.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Drive** | 0 to 36 dB | 12 dB | The gain into the curve |
| **Shape** | Soft or Hard | Soft | Soft rounds the peaks off. Hard cuts them flat at the ceiling |
| **Ceiling** | −24 to 0 dB | −1 dB | The level the curve flattens at |
| **Mix** | 0 to 100% | 100% | The clipped sound against the dry one |

## Good to know

- **Drive** starts at 12 dB, so the plugin clips as soon as you load it.
- It isn't a true-peak limiter: filtering back down to the session's rate can leave peaks a little
  over the ceiling. Use [Open Limiter](../open-limiter) to guard an output.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p clipper --release
```

This writes `target/bundled/OpenClipper.vst3` and `OpenClipper.clap`. There's also a standalone app:

```sh
cargo run -p clipper --release --bin clipper-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p clipper --lib
```

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
