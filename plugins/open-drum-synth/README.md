# Open Drum Synth

A drum synth played from MIDI, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

Its drums are synthesised, not sampled. **Only the kick is built so far.** It plays from MIDI note
36, on any channel, follows the velocity, and falls from 150 to 45 Hz. Other notes make no sound.
The snare, the clap, the hats and the tom are planned in the design.

It's an instrument with a stereo output and no audio input.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Volume** | −60 to +6 dB | 0 dB | The output level |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p drum_synth --release
```

This writes `target/bundled/DrumSynth.vst3` and `DrumSynth.clap`. There's also a standalone app:

```sh
cargo run -p drum_synth --release --bin drum-synth-standalone -- --midi-input ""
```

An empty `--midi-input` lists the available MIDI inputs. Pass one of the names to play it.

## Tests

```sh
cargo test -p drum_synth --lib
```

The design, and what's still planned, is in [`docs/design.md`](docs/design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
