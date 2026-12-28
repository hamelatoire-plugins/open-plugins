# Open Formant Shifter

A formant shifter and harmoniser for bass, in VST3 and CLAP formats (plus an Audio Unit on macOS),
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

<img src="docs/screenshots/plugin.png" alt="Open Formant Shifter playing a bass line with a third and a fifth above it: a readout of the shift and the formants, a five-second graph of the waveform with the lead and both voices drawn over it, and the controls for the lead, the low end, MIDI, the two voices and the scale" width="720">

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

## What it does

It makes a note sound as if it came from a bigger or smaller instrument without changing the note,
and adds up to two harmony voices. The low end stays as it was played. It works on a voice too.

- **Factory presets**, thirteen of them, and **user presets**, saved as JSON files in
  `Documents/Hamelatoire/Open Formant Shifter/Presets` (`~/Library/Audio/Presets/Hamelatoire/...` on
  macOS). Both leave the MIDI switch, the root note, the key and the scale where they are.
- A readout of the shift and the formants, the note it hears, and a graph of the last five seconds
  with the lead and both voices drawn over the waveform. Drag the readout up or down to change the
  pitch (hold Shift for cents) and double-click it to reset.

Mono or stereo. The window can be resized.

## Controls

These are the window's names. A host lists a few in full, such as Keep low end dry for **Keep dry**.

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Formant** | −30 to +30% | 0% | Moves the body of the note and leaves the pitch alone. Left is larger, right is smaller |
| **Pitch** | −12 to +12 semitones | 0 | Shifts the note and leaves the body alone |
| **Fine** | −100 to +100 cents | 0 | Adds to **Pitch** |
| **Mix** | 0 to 100% | 100% | The shifted sound and its voices against the dry sound |
| **Keep dry** | On or off | On | Leaves everything below the crossover untouched. Turn it off to shift the whole sound |
| **Crossover** | 80 to 200 Hz | 120 Hz | Where **Keep dry** splits the sound |
| **Voice 1** and **Voice 2** | On or off | Off | Adds a harmony voice |
| Each voice's **Interval** | −12 to +12 semitones | +7 and +12 | Its distance from the lead |
| Each voice's **Cents** | −100 to +100 | 0 | Detunes the voice |
| Each voice's **Level** | −36 to +6 dB | −6 dB | The voice's level |
| Each voice's **Pan** | Left to right | Centre | Where the voice sits |
| **Snap voices** | On or off | Off | Moves each voice to the nearest note of the key and scale |
| **Key** | C to B | C | The key for **Snap voices** |
| **Scale** | Major, Minor, Harmonic minor, Major pentatonic, Minor pentatonic or Blues | Major | The scale for **Snap voices** |
| **Shift by note** | On or off | Off | MIDI control: a held note shifts the sound by its distance from **Root**, on top of the knobs |
| **Root** | 0 to 127 | 60 | The MIDI note that shifts by nothing |

## Good to know

- **It's for one note at a time.** Chords and drums come out rough when shifted. For those, use
  [Open Pitch Shifter](../open-pitch-shifter).
- **The latency is 80 ms,** whatever the settings. The host is told, so the sound stays in time with
  the other tracks, but it's too long to play live through. The standalone can't report it, so its
  output is late by that much.
- MIDI control needs a host that sends MIDI to effects.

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

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

On a Mac, the shared scripts build the Audio Unit:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p formant_shifter --lib
```

The decisions behind the design are recorded in [`docs/adr/`](docs/adr).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
