# Open Shimmer Reverb

A shimmer reverb, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls
can still change.

![The window: the tail and each round of the shimmer rising out of it, what goes up again, and the controls](docs/screenshots/plugin.png)

## What it does

It's a reverb whose tail climbs: what comes out is pitched up an octave and sent round again, so
each round is higher than the last. The note's own tail stays as it is underneath. Sound under
150 Hz never enters the climb, so a bass keeps its low end.

Mono or stereo. No latency: at a mix of 0% the sound passes through untouched.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Mix** | 0 to 100% | 30% | The reverb against the dry sound. At 50% both are at full level |
| **Shimmer** | 0 to 90% | 40% | How much of the tail goes round again, pitched up. At 0% it's a plain reverb |
| **Interval** | Octave, Octave + fifth, Two octaves | Octave | How far up each round goes |
| **Decay** | 0.2 to 20 s | 3 s | How long the tail takes to fall by 60 dB |
| **Low cut** | 25 Hz to 1 kHz | 200 Hz | Keeps lows out of the reverb, 12 dB per octave |
| **High cut** | 1 to 20 kHz | 9 kHz | Takes highs out of the reverb, 12 dB per octave |
| **Output** | −24 to +12 dB | 0 dB | The output level |

## The window

**Tail** is the reverb after one hit, and each round of the shimmer that rises out of it, so many
semitones up. The two marks at its right are the reverb and the shimmer playing now. **Tone** is what
the cuts leave of the reverb, and the part of it that goes up again.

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

The design is in [`docs/adr/`](docs/adr/).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
