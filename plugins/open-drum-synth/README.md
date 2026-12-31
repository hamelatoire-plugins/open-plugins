# Open Drum Synth

A drum synth played from MIDI, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls and sounds can still
change.

![Open Drum Synth's window: a pad for each of the six drums with its waveform on it and Tune, Decay, Level and Pan knobs below, and an output meter with a Volume knob. The tom's pad is lit](docs/screenshots/plugin.png)

## What it does

Six drums, synthesised rather than sampled, each on its own MIDI note, on any channel:

| Drum | Note |
| --- | --- |
| Kick | 36 (C2) |
| Snare | 38 (D2) |
| Clap | 39 (D#2) |
| Closed hat | 42 (F#2) |
| Open hat | 46 (A#2) |
| Tom | 45 (A2) |

Middle C is C4 here; some hosts call it C3, and show these an octave lower. They are the General
MIDI notes, so most drum patterns play the right drums. Other notes make no sound.

A drum gets louder with velocity and rings out by itself, however long the note is. A closed hat
cuts an open one, and the other way round.

It's an instrument with a stereo output and no audio input. No latency.

## The window

Each drum has a pad that shows its waveform. Click a pad to play it: the higher up you click, the
louder it is. Tab reaches the pads too, and Space or Enter plays one. A pad lights while its drum
sounds, and its waveform follows Tune and Decay.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Volume** | −60 to +6 dB | 0 dB | The output level |

Each drum also has these four:

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Tune** | −12 to +12 semitones | 0 | Its pitch, from the next hit |
| **Decay** | 25 to 400% | 100% | How long it rings, from the next hit |
| **Level** | −60 to +6 dB | 0 dB | Its level |
| **Pan** | Left to right | Middle | Its place |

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

The design is in
[`docs/adr/0004-the-drums-their-notes-and-their-controls.md`](docs/adr/0004-the-drums-their-notes-and-their-controls.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
