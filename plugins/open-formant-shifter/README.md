# Open Formant Shifter

A pitch shifter that is meant to become a formant shifter and harmoniser for bass, in VST3 and CLAP
formats (plus an Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

**Status: in development, with no formant control yet.** There is nothing to download. Today it
does what [Open Pitch Shifter](../open-pitch-shifter) does, with the same engine: formants move
with the pitch. To shift pitch, use that plugin, which is released. The formant control and the
harmoniser are a design, in [ADR 0015](docs/adr/0015-formant-shifter-and-harmoniser-design.md).

<img src="docs/screenshots/plugin.png" alt="Open Formant Shifter shifting a plucked tone a fifth up: a large +7.00 readout, a five-second graph of the waveform with the shift drawn over it, and the Pitch, Fine, Grain size, Jitter and Mix knobs" width="720">

## What it does today

- Shifts any sound by up to **two octaves** either way: **Pitch** in semitones and **Fine** in
  cents. A voice shifted up sounds smaller and one shifted down sounds larger, because the
  formants move too.
- **Grain size** from 10 to 200 ms: short grains keep drums and plucks tight, long grains keep
  held notes smooth.
- **Correlate** lines each grain up with the one before, so held notes don't flutter. Turn it off
  and use **Jitter** for a looser, chorus-like shift.
- **MIDI** control: a held note shifts the sound by its distance from the **Root** note, on top of
  the knobs. This needs a host that sends MIDI to effects.
- **Mix** of the shifted sound with the original.
- **Factory presets**, eleven of them, and **user presets**, saved as JSON files in
  `Documents/Hamelatoire/Open Formant Shifter/Presets`
  (`~/Library/Audio/Presets/Hamelatoire/...` on macOS). Both leave the MIDI switch and the root
  note where they are.
- A large readout of the shift, with its ratio and interval, and a graph of the last five seconds
  of the waveform with the shift drawn over it. Drag the readout up or down to change the pitch
  (hold Shift for cents) and double-click it to reset.
- The latency depends on the grain size: about 8 to 110 ms, and 40 ms at the default. The host is
  told, so the sound stays in time with the other tracks.
- Mono or stereo. The window can be resized.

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

The scripts for the Audio Unit (`au/`) and the installers (`installer/`) are here too. The root
[`AGENTS.md`](../../AGENTS.md) says how to run them by hand.

## Tests

```sh
cargo test -p formant_shifter --lib
```

Decisions behind the design are recorded in [`docs/adr/`](docs/adr).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
