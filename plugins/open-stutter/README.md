# Open Stutter

A stutter for bass that leaves the low end alone, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It repeats the last slice of the highs on a rhythm, and everything below 120 Hz plays on. The rhythm
follows the host's tempo, or 120 BPM if the host gives none.

Mono or stereo. No latency: it repeats what has already played.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **On** | On or off | Off | Starts the stutter. Off, the sound passes bit for bit |
| **Division** | 1/4, 1/8, 1/16 or 1/32 | 1/16 | The length of one step |
| **Slice** | 0.05 to 1 | 0.25 | The length of the repeated slice, as a part of the step |
| **Gate** | 0 to 1 | 0.5 | How much of each step stutters |
| **Mix** | 0 to 1 | 1 | How much of the highs the stutter replaces |

## Good to know

- The effect is **off** when you load it. Turn on **On** first.
- **The steps fall on the song's beats** while the host plays. When it's stopped, or doesn't say where
  the song is, they run on at its tempo.
- After you start playback or jump to another place, the stutter waits for the next step.
- A slice is never shorter than 20 ms. At fast settings, a smaller **Slice** makes no difference.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p stutter --release
```

This writes `target/bundled/OpenStutter.vst3` and `OpenStutter.clap`. There's also a standalone app:

```sh
cargo run -p stutter --release --bin stutter-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p stutter --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-stutter-glitch-design.md`](docs/adr/0001-stutter-glitch-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
