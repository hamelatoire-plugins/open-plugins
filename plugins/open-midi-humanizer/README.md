# Open MIDI Humanizer

A MIDI humaniser, in VST3 and CLAP formats (plus an Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It moves the velocity of each note by a random amount, starts it a little late and holds it a little
longer, so a programmed part sounds less like a machine. Controllers, pitch bend and program changes
pass through untouched.

The plugin makes MIDI, not sound: send its output to a synth or a sampler. Its audio output is
silent, or absent in hosts that accept that.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Velocity** | 0 to 40 steps | 8 steps | The furthest a note's velocity can move, up or down, out of 127 |
| **Timing** | 0 to 50 ms | 10 ms | The latest a note can start. It ends as much later, so its length stays the same |
| **Length** | 0 to 100 ms | 20 ms | The most a note can be lengthened |
| **Seed** | 0 to 9999 | 1 | Picks the series of random amounts |
| **Bypass** | On or off | Off | Passes the MIDI through untouched |

## Good to know

- A note never drops to velocity 0, which would silence it.
- **Notes are only ever late, never early,** so the plugin adds no latency. Playing live through it
  feels late: set Timing to 0 for that.
- **A lengthened note stops where the next one on the same key starts,** so repeated notes stay
  separate. Different notes can overlap, which a mono synth may play as a slide.
- When you stop the song or turn on Bypass, the notes still waiting are sent at once. None hangs.
- **The amounts follow the count of notes since playback started.** The same seed gives the same
  result each time you play from the same place, and each time round a loop. Starting from another
  place gives other amounts.
- If your DAW doesn't tell plugins where its loop is, the first note of each round can get other
  amounts.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p midi_humanizer --release
```

This writes `target/bundled/MidiHumanizer.vst3` and `MidiHumanizer.clap`. There's also a standalone
app:

```sh
cargo run -p midi_humanizer --release --bin midi-humanizer-standalone -- --midi-input ""
```

An empty `--midi-input` lists the available MIDI inputs. Pass one of the names, and a
`--midi-output`, to use it.

On a Mac, the shared scripts build the Audio Unit:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p midi_humanizer --lib
```

The decisions behind the design are recorded in [`docs/adr/`](docs/adr).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
