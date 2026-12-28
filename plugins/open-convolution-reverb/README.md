# Open Convolution Reverb

A convolution reverb that loads any WAV impulse response, in VST3 and CLAP formats (plus an
Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

<img src="docs/screenshots/plugin.png" alt="Open Convolution Reverb with a stereo hall response loaded: its waveform on a dB scale with the start and end markers, its frequency response with the filters drawn in, and the Start, Length, Low cut, High cut, Mix and Output knobs with the Normalize switch" width="720">

**Status: an unreleased skeleton.** There is nothing to download yet. The convolution is
[`crates/convolution`](../../crates/convolution), shared with Open IR Loader. The loading, the
filters and the editor were copied from [Open IR Loader](../open-ir-loader). No control made for a
reverb, such as a pre-delay, is built yet.

## What it does today

- Loads a **WAV** impulse response (mono or stereo, 8 to 32-bit integer or 32-bit float, any
  sample rate) with **Load IR…**, and steps through the other files in its folder with **◀** and
  **▶**. It's resampled to the session's rate.
- **Zero latency:** the start of the response is convolved directly and the rest by FFT, so
  nothing is delayed.
- **Start** skips up to 200 ms of the beginning, and **Length** keeps from 10 ms to 2 s of what
  follows. Two seconds is the most it plays: a longer response is cut there, with a short fade.
- **Normalize** scales the response so noise comes out as loud as it went in. Turn it off to play
  a file at its own level.
- **Low cut** and **High cut** (12 dB per octave) on the convolved sound, **Mix** with the dry
  sound, and **Output** level.
- Shows the response's waveform, with what Start and Length keep, and its frequency response with
  the filters applied.
- A stereo response keeps its channels apart: left through left, right through right. A mono
  response serves both channels.
- The session saves the file's path, not its audio, and loads it again when it opens. With no file
  loaded, the sound passes through.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p convolution_reverb --release
```

This writes `target/bundled/ConvolutionReverb.vst3` and `ConvolutionReverb.clap`. There's also a
standalone app:

```sh
cargo run -p convolution_reverb --release --bin convolution-reverb-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

On Linux, the file dialog uses the XDG desktop portal, which GNOME, KDE and most other desktops
provide.

The scripts for the Audio Unit (`au/`) and the installers (`installer/`) are here too. The root
[`AGENTS.md`](../../AGENTS.md) says how to run them by hand.

## Tests

```sh
cargo test -p convolution_reverb --lib
```

Decisions behind the design are recorded in [`docs/adr/`](docs/adr).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
