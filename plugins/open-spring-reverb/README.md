# Open Spring Reverb

A spring reverb, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

There are no springs yet. **The wet sound is only the input through the low cut and the high cut,**
with no echo or tail. The springs, their chirp and their drip are designed but not built.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Mix** | 0 to 100% | 30% | The filtered sound against the dry one. At 0% the sound isn't filtered |
| **Low cut** | 20 Hz to 1 kHz | 180 Hz | Takes lows out of the wet sound, 6 dB per octave |
| **High cut** | 1 to 20 kHz | 8 kHz | Takes highs out of the wet sound, 6 dB per octave |
| **Output** | −24 to +6 dB | 0 dB | The output level |
| **Decay** | 0.3 to 8 s | 2 s | Does nothing yet |
| **Tension** | 0 to 100% | 50% | Does nothing yet |
| **Drip** | 0 to 100% | 30% | Does nothing yet |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p spring --release
```

This writes `target/bundled/OpenSpringReverb.vst3` and `OpenSpringReverb.clap`. There's also a
standalone app:

```sh
cargo run -p spring --release --bin spring-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p spring --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-spring-reverb-design.md`](docs/adr/0001-spring-reverb-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
