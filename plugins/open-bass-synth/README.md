# Open Bass Synth

A bass synth that you play with your bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It listens to the audio coming in, follows its pitch from 25 to 500 Hz, and plays one of eleven
voices through a filter that your playing strength opens. **It takes audio, not MIDI.** It's the
synth from [Open Bass Pedalboard](../open-bass-pedalboard).

The voices are Saw, Square, Sub pulse, Twin saw, Octave stack, Squelch, Wobble, Chip, Sweep down,
Glide and Ghost.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Synth** | On or off | Off | Off, the sound passes through |
| **Synth voice** | The eleven voices | Saw | The sound the synth makes |
| **Synth dry** | 0 to 100% | 0% | The bass beside the synth |
| **Synth level** | 0 to 100% | 100% | The level of the synth |
| **Synth sensitivity** | 0 to 100% | 50% | How much playing strength opens the synth and its filter |
| **Synth control** | 0 to 100% | 50% | The filter's cutoff. In Wobble it's the speed, from 0.5 to 8 Hz, and in Glide the glide time. Chip ignores it |

## Good to know

- The synth is **off** when you load it. Turn on **Synth** first.
- It follows one note at a time.
- It registers itself as an instrument, so a host may list it with the synths. It needs a track with
  audio going into it.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_bass_synth --release
```

This writes `target/bundled/OpenBassSynth.vst3` and `OpenBassSynth.clap`. There's also a standalone
app:

```sh
cargo run -p open_bass_synth --release --bin bass-synth-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p open_bass_synth --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-port-from-the-pedalboard.md`](docs/adr/0001-port-from-the-pedalboard.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
