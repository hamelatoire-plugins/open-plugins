# Open Dynamic EQ

A one-band dynamic EQ, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

A bell at one frequency whose gain follows the level around it. **Cut** turns the band down when
it's louder than the threshold. **Boost** turns it up when it's quieter. It reaches down to 25 Hz
for bass.

Mono or stereo. In stereo, the louder channel sets the gain for both. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Frequency** | 25 Hz to 12 kHz | 250 Hz | The centre of the band |
| **Q** | 0.3 to 8 | 1 | The width of the band. Higher is narrower |
| **Direction** | Cut or Boost | Cut | Which way the band moves |
| **Threshold** | −60 to 0 dB | −18 dB | The level where it starts to move |
| **Ratio** | 1:1 to 20:1 | 3:1 | How strongly it moves. 1:1 does nothing |
| **Range** | 0 to 24 dB | 12 dB | The furthest it can move |
| **Attack** | 0.05 to 200 ms | 10 ms | How fast it reacts to a louder band |
| **Release** | 5 to 1000 ms | 120 ms | How fast it lets go |

## Good to know

- **Boost** also turns up a band that's silent, by up to **Range**. That includes the noise between
  notes.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p dynamic_eq --release
```

This writes `target/bundled/OpenDynamicEq.vst3` and `OpenDynamicEq.clap`. There's also a standalone
app:

```sh
cargo run -p dynamic_eq --release --bin dynamic-eq-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p dynamic_eq --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-dynamic-eq-design.md`](docs/adr/0001-dynamic-eq-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
