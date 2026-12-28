# Open Formant Shifter

A formant shifter and harmoniser for bass, in VST3 and CLAP formats (plus an Audio Unit on macOS),
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui. It makes a note
sound as if it came from a bigger or smaller instrument without changing the note, and adds up to two
harmony voices while the low end stays as it was played. It works on a voice too.

**Status: in development.** There is nothing to download yet, and the controls can still change.

<img src="docs/screenshots/plugin.png" alt="Open Formant Shifter playing a bass line with a third and a fifth above it: a readout of the shift and the formants, a five-second graph of the waveform with the lead and both voices drawn over it, and the controls for the lead, the low end, MIDI, the two voices and the scale" width="720">

## What it does

- **Formant** moves the body of the note by up to 30% either way, and leaves the pitch alone. Left is
  larger and heavier, right is smaller and lighter.
- **Pitch** and **Fine** shift the note by up to an octave either way, and leave the body alone, so a
  voice shifted up doesn't sound like a chipmunk.
- **Two harmony voices,** each with its interval, cents, level and pan.
- **Snap voices** moves each voice to the nearest note of a key and scale you choose, so a third stays
  a third of the song.
- **Keep dry** leaves everything below a crossover (80 to 200 Hz) untouched, so a harmony never
  muddies the bottom of a bass. Turn it off to shift the whole sound, as for a voice or drop tuning.
- **MIDI** control: a held note shifts the sound by its distance from the **Root** note, on top of
  the knobs. This needs a host that sends MIDI to effects.
- **Mix** of the shifted sound and its voices with the original.
- **Factory presets**, thirteen of them, and **user presets**, saved as JSON files in
  `Documents/Hamelatoire/Open Formant Shifter/Presets`
  (`~/Library/Audio/Presets/Hamelatoire/...` on macOS). Both leave the MIDI switch, the root note,
  the key and the scale where they are.
- A readout of the shift and the formants, the note it hears, and a graph of the last five seconds
  with the lead and both voices drawn over the waveform. Drag the readout up or down to change the
  pitch (hold Shift for cents) and double-click it to reset.
- Mono or stereo. The window can be resized.

## Good to know

- **It's for one note at a time.** Chords and drums come out rough when shifted. For those, use
  [Open Pitch Shifter](../open-pitch-shifter).
- **The latency is 80 ms,** whatever the settings. The host is told, so the sound stays in time with
  the other tracks, but it's too long to play live through.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p formant_shifter --release
```

This writes `target/bundled/FormantShifter.vst3` and `FormantShifter.clap`. There's also a
standalone app:

```sh
cargo run -p formant_shifter --release --bin formant-shifter-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it. The
standalone can't report its latency, so its output is late by that much.

The shared scripts in the root `packaging/` build the Audio Unit and the installers. The root
[`AGENTS.md`](../../AGENTS.md) says how to run them by hand.

## Tests

```sh
cargo test -p formant_shifter --lib
```

Decisions behind the design are recorded in [`docs/adr/`](docs/adr).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
