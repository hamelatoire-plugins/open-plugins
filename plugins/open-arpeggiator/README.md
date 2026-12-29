# Open Arpeggiator

A MIDI arpeggiator, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Hold a chord, and it plays the notes one at a time, in time with the host. It makes MIDI, not
sound, so send its output to a synth:

- **Reaper and Bitwig Studio:** put it before the synth on the same track.
- **Ableton Live:** put it on a MIDI track of its own, and set the synth's track to take its MIDI
  from it.

It plays while the host plays, and is silent while the host is stopped. Notes fall on the song's
grid, so it follows loops, jumps and tempo changes. The pattern starts from its first note with each
new chord, and each time the song starts, jumps or loops.

It holds up to 16 keys. Each note keeps the velocity and the channel of its key. Pitch bend, the
pedals and the other controllers go through to the synth.

Its audio output is silent, or absent in hosts that accept that. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Rate** | 1/4 to 1/32, straight, triplet (T) or dotted (D) | 1/16 | The time from one note to the next |
| **Direction** | Up, Down, Up-down, As played or Random | Up | The order of the notes |
| **Octaves** | 1 to 4 | 1 | How many octaves the pattern covers |
| **Gate** | 5 to 100% | 50% | The length of each note, as a share of the rate |
| **Seed** | 0 to 9999 | 1 | Which random order Random plays. The same seed plays the same way each time |
| **Bypass** | On or off | Off | Passes what you play straight through |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p arpeggiator --release
```

This writes `target/bundled/Arpeggiator.vst3` and `Arpeggiator.clap`. There's also a standalone app:

```sh
cargo run -p arpeggiator --release --bin arpeggiator-standalone -- --midi-input ""
```

An empty `--midi-input` lists the available MIDI inputs. Pass one of the names, and a
`--midi-output`, to use it. `--tempo` sets its tempo.

## Tests

```sh
cargo test -p arpeggiator --lib
```

The design is in
[`docs/adr/0001-arpeggiator-design.md`](docs/adr/0001-arpeggiator-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
