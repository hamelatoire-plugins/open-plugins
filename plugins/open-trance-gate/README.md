# Open Trance Gate

A trance gate for bass, in time with the host, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It chops the sound into sixteenth notes: one on, one off, all through the bar. The edges are
smoothed so it doesn't click. That's the only pattern so far. A choice of patterns and a way to keep
the lows are planned.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Depth** | 0 to 100% | 100% | How far the closed steps drop. 100% is silent |
| **Edge** | 0.5 to 20 ms | 3 ms | How softly the gate opens and closes |

## Good to know

- **It only chops while the host plays.** With the transport stopped, the sound passes.
- The pattern counts bars of four beats.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p trance-gate --release
```

This writes `target/bundled/OpenTranceGate.vst3` and `OpenTranceGate.clap`. There's also a
standalone app:

```sh
cargo run -p trance-gate --release --bin trance-gate-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p trance-gate --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-trance-gate-design.md`](docs/adr/0001-trance-gate-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
