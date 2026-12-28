# Open Shimmer Reverb

A shimmer reverb, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

There's no reverb yet. **The sound passes through, with an output level.** The design is a reverb
whose tail rises an octave with each repeat, with the lows kept out of the loop.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Output** | −24 to +12 dB | 0 dB | The output level |
| **Mix** | 0 to 100% | 30% | Does nothing yet |
| **Shimmer** | 0 to 90% | 40% | Does nothing yet |
| **Decay** | 0.2 to 20 s | 3 s | Does nothing yet |
| **Low cut** | 25 Hz to 1 kHz | 200 Hz | Does nothing yet |
| **High cut** | 1 to 20 kHz | 9 kHz | Does nothing yet |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p shimmer --release
```

This writes `target/bundled/OpenShimmerReverb.vst3` and `OpenShimmerReverb.clap`. There's also a
standalone app:

```sh
cargo run -p shimmer --release --bin shimmer-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p shimmer --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-shimmer-reverb-design.md`](docs/adr/0001-shimmer-reverb-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
