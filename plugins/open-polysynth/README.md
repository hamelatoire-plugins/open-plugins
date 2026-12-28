# Open Polysynth

An eight-voice polyphonic synth, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Each voice has one oscillator, a resonant low-pass filter and an envelope. Notes come in over MIDI
on any channel and follow their velocity. When all eight voices are busy, a new note takes over the
quietest one that's fading out, or else the oldest.

It's an instrument with a stereo output, the same on both sides, and no audio input.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Waveform** | 0, 1 or 2 | 1 | 0 is a sine, 1 a saw and 2 a square |
| **Attack** | 1 ms to 5 s | 10 ms | The time to reach full level |
| **Decay** | 1 ms to 5 s | 300 ms | The time to fall to the sustain level |
| **Sustain** | 0 to 100% | 70% | The level while the key is held |
| **Release** | 1 ms to 5 s | 400 ms | The time to fade out |
| **Cutoff** | 20 Hz to 20 kHz | 8 kHz | The low-pass filter's frequency |
| **Resonance** | 0 to 100% | 10% | The filter's peak |
| **Volume** | −60 to +6 dB | −6 dB | The output level |

## Good to know

- Each step of the envelope takes at least 5 ms, even when it's set shorter, so notes don't click.
- It ignores pitch bend, the mod wheel and the sustain pedal.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p polysynth --release
```

This writes `target/bundled/OpenPolysynth.vst3` and `OpenPolysynth.clap`. There's also a standalone
app:

```sh
cargo run -p polysynth --release --bin polysynth-standalone -- --midi-input ""
```

An empty `--midi-input` lists the available MIDI inputs. Pass one of the names to play it.

## Tests

```sh
cargo test -p polysynth --lib
```

The design, and what's still planned, is in [`docs/adr/0001-design.md`](docs/adr/0001-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
