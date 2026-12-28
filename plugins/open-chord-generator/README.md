# Open Chord Generator

A MIDI chord generator, in VST3 and CLAP formats (plus an Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

The lowest key you hold becomes the root of a chord, so a bass note can play its own chord. Keys
held above it are ignored, whatever channel they're on. The chord takes the velocity of the root's
key.

The plugin makes MIDI, not sound: send its output to a synth or a sampler. Its audio output is
silent, or absent in hosts that accept that.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Quality** | Major, Minor, Dominant 7, Major 7, Minor 7, Sus 2, Sus 4 or Power 5 | Major | The chord's shape |
| **Inversion** | 0 to 2 | 0 | Root position, first or second inversion |
| **Octave** | −2 to +2 | 0 | Moves the chord by octaves |
| **MIDI channel** | 1 to 16 | 1 | The channel the chord goes out on |
| **MIDI thru** | On or off | Off | Sends the incoming MIDI out too |
| **Bypass** | On or off | Off | Stops the chord and passes the MIDI through |

## Good to know

- Chord notes outside the MIDI range are left out.
- Power 5 has two notes, so its second inversion is the same as its first.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p chord_generator --release
```

This writes `target/bundled/ChordGenerator.vst3` and `ChordGenerator.clap`. There's also a
standalone app:

```sh
cargo run -p chord_generator --release --bin chord-generator-standalone -- --midi-input ""
```

An empty `--midi-input` lists the available MIDI inputs. Pass one of the names, and a
`--midi-output`, to use it.

On a Mac, the shared scripts build the Audio Unit:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p chord_generator --lib
```

The design, and what's still planned, is in [`docs/design.md`](docs/design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
