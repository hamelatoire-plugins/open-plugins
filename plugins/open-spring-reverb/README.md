# Open Spring Reverb

A spring reverb, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls
can still change.

![The window: the chirps the springs make of a click, their level over four seconds, and the controls](docs/screenshots/plugin.png)

## What it does

It sounds like the spring tank in a guitar amplifier. Four springs, two a side, turn each note into
a string of echoes, and each echo into a chirp: the lows arrive first and the highs last. When a
note starts, the springs rattle. The dry sound is never filtered, and by default the lows stay out
of the springs, so a bass keeps its low end.

Mono or stereo. No latency: at a mix of 0% the sound passes through untouched.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Mix** | 0 to 100% | 30% | The springs against the dry sound. At 50% both are at full level |
| **Low cut** | 20 Hz to 1 kHz | 180 Hz | Takes lows out of the springs' sound, 12 dB per octave |
| **High cut** | 1 to 20 kHz | 8 kHz | Takes highs out of the springs' sound, 12 dB per octave |
| **Output** | −24 to +6 dB | 0 dB | The output level |
| **Decay** | 0.3 to 8 s | 2 s | How long the tail takes to fall by 60 dB |
| **Tension** | 0 to 100% | 50% | Low is a soft, dark tank with short chirps. High is a bright one with long chirps |
| **Drip** | 0 to 100% | 30% | How much the springs rattle when a note starts. A held note isn't changed |

## The window

**A click's echoes** shows when each pitch of each echo arrives, for the springs of both sides. Tension
bends the lines, Decay and the cuts fade them, and Drip adds its rattle, which lights up when a note
starts. **Level** is the input and the springs over the last four seconds. The dashed line falls as
fast as Decay says.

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

The design is in [`docs/adr/`](docs/adr/).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
