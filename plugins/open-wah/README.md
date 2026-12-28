# Open Wah

A wah pedal with a range for bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

A resonant filter sweeps up as you move the pedal, and some of the lows stay under it, so a low E
keeps its weight. Automate **Position** from the host to rock the wah. It's ported from [Open Bass
Pedalboard](../open-bass-pedalboard).

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Position** | 0 to 100% | 50% | The pedal, from heel (0%) to toe (100%) |
| **Range** | Bass or Guitar | Bass | Bass sweeps from 180 Hz to 1.6 kHz, Guitar from 350 Hz to 2.2 kHz |
| **Q** | 0 to 100% | 25% | The resonance, from a Q of 2 to 10 |
| **Q Follow** | 0 to 100% | 100% | How far the resonance falls as the pedal goes up |
| **Lows** | 0 to 100% | 50% | How much low end stays in the wah |
| **Mix** | 0 to 100% | 100% | The wah against the dry sound |

## Good to know

- The wah has no switch of its own. Use the host's bypass, or set **Mix** to 0%.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p wah --release
```

This writes `target/bundled/Wah.vst3` and `Wah.clap`. There's also a standalone app:

```sh
cargo run -p wah --release --bin wah-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p wah --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-port-the-pedalboard-wah.md`](docs/adr/0001-port-the-pedalboard-wah.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
