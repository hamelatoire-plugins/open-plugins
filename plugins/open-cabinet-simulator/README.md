# Open Cabinet Simulator

A bass cabinet simulator with no impulse response to load, in VST3 and CLAP formats, written in Rust
with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Choose a speaker, an enclosure and a microphone position, and it works out the filters. It's the
built-in cabinet from [Open Bass Pedalboard](../open-bass-pedalboard).

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Cabinet** | On or off | On | Off, the sound passes bit for bit |
| **Speaker** | 8x10, 4x10, 1x15 or 2x12 | 4x10 | The speakers in the cabinet |
| **Enclosure** | Ported or sealed | Ported | How the lows roll off |
| **Mic** | On-axis or off-axis, near or far | On-axis, near | Where the microphone stands |
| **Mix** | 0 to 100% | 100% | The cabinet against the dry sound |
| **Level** | −24 to +12 dB | 0 dB | The output level |

## Good to know

- The cabinets are design values. They haven't been checked against a measured cabinet yet.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_cabinet_simulator --release
```

This writes `target/bundled/OpenCabinetSimulator.vst3` and `OpenCabinetSimulator.clap`. There's also
a standalone app:

```sh
cargo run -p open_cabinet_simulator --release --bin cabinet-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p open_cabinet_simulator --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-standalone-port-of-the-built-in-cabinet.md`](docs/adr/0001-standalone-port-of-the-built-in-cabinet.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
