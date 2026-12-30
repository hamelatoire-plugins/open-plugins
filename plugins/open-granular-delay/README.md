# Open Granular Delay

A granular delay for bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![The window: four grains over the sound they play back, their pitch and pan, and the controls](docs/screenshots/plugin.png)

## What it does

It plays what you just played back as many short, overlapping grains. A few of them close together
are a delay. Scattered, dense or pitched, they turn into a texture behind the note. Each grain lines
up with the one before, and panning leaves the lows in the centre, so the low end stays solid.

It starts with **Mix** at 0%, where the sound passes through untouched. Turn it up to hear the grains.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Mix** | 0 to 100% | 0% | The grains against the dry sound. At 50% both are at full level |
| **Grain** | 80 to 400 ms | 150 ms | The length of each grain |
| **Density** | 1 to 40 a second | 8 | How many grains start each second. Few short ones leave gaps, many blend into a texture |
| **Pitch** | −12 to +12 semitones | 0 | The pitch of the grains |
| **Spread** | 0 to 100% | 20% | Scatters the grains, up to half a second further back, and pans them apart. At 0% the grains are a clean delay |
| **Feedback** | 0 to 90% | 0% | How much of the grains goes back in, to repeat |
| **Tone** | 40 to 400 Hz | 80 Hz | Takes the lows below this out of each repeat, 12 dB per octave |
| **Delay** | 0 to 2 s | 0.25 s | How far back the grains play from. Never less than one grain: with Grain at 150 ms, anything below 0.15 s is 0.15 s |

## The window

The graph is the last moments of sound, with now at the right. Under the grains is what they play back: the
input above the line, and what **Feedback** added below it. Each grain is over the stretch it plays, as wide as
it is long and as high as its fades have it there. The white line is where it's reading. New grains start
between **Delay** and as far back as **Spread** scatters them.

Beside it is each grain's pitch, and where it is between left and right. Above it is how many grains overlap, or
how long the silence between them is.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p granular_delay --release
```

This writes `target/bundled/GranularDelay.vst3` and `GranularDelay.clap`. There's also a standalone
app:

```sh
cargo run -p granular_delay --release --bin granular-delay-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p granular_delay --lib
```

The design, and what's still planned, are in
[`docs/adr/0002-granular-delay-design.md`](docs/adr/0002-granular-delay-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
