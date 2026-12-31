# Open Convolution Reverb

A convolution reverb with rooms, halls and plates built in, that also loads any WAV impulse response, in VST3 and CLAP formats (plus an Audio
Unit on macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

<img src="docs/screenshots/plugin.png" alt="Open Convolution Reverb with its built-in concert hall loaded: its waveform on a dB scale with the start and end markers, its frequency response with the filters drawn in, and the Pre-delay, Size, Decay, Damping, Start, Length, Low cut, High cut, Width, Mix and Output knobs with the Normalize switch" width="720">

**[Download](https://hamelatoire-plugins.github.io/open-convolution-reverb/#download)** the latest release for Windows, macOS and Linux.

<img src="docs/screenshots/rooms-menu.png" alt="The menu of built-in rooms, open: Wooden room, Live room and Echo chamber under Rooms, Small hall, Concert hall and Cathedral under Halls, and Bright plate and Dark plate under Plates" width="720">

## What it does

- Comes with eight **built-in rooms**: a wooden room, a live room, an echo chamber, a small hall, a concert
  hall, a cathedral, and a bright and a dark plate. The plugin works them out itself, so they add nothing to
  the download.
- Loads a **WAV** impulse response (mono or stereo, 8 to 32-bit integer or 32-bit float, any sample
  rate) with **Load IR…**, and steps through the other files in its folder, or the built-in rooms, with **◀** and **▶**.
  It's resampled to the session's rate.
- Shapes it as a reverb: **Pre-delay** before it, **Size** to stretch it, **Decay** to shorten it,
  **Damping** to darken it as it rings, and **Width** for its stereo image.
- Shows the response's waveform as **Size**, **Decay** and **Damping** leave it, with what **Start** and **Length** keep, and its frequency response
  with the filters applied.
- A stereo response keeps its channels apart: left through left, right through right. A mono
  response serves both channels.
- The session saves which room it is, or the file's path and not its audio, and loads it again when it opens.

Mono or stereo. No latency: the start of the response is convolved directly and the rest by FFT, so a
ten-second hall costs little more than a short room. The window can be resized.

The convolution is [`crates/convolution`](../../crates/convolution), shared with [Open IR
Loader](../open-ir-loader).

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Pre-delay** | 0 to 250 ms | 0 ms | How long after the dry sound the reverb begins |
| **Size** | 50 to 200% | 100% | Stretches the room or shrinks it. Larger is longer and darker |
| **Decay** | 10 to 100% | 100% | How long the reverb lasts, as a share of the response's own reverb time |
| **Damping** | 0 to 100% | 0% | How much sooner the highs die away than the lows |
| **Start** | 0 to 200 ms | 0 ms | Skips the beginning of the response |
| **Length** | 10 ms to 10 s | 10 s | How much to keep after that |
| **Normalize** | On or off | On | Scales the response so noise comes out as loud as it went in. Off plays the file at its own level |
| **Low cut** | Off, then up to 500 Hz | Off | Takes lows out of the reverb, 12 dB per octave |
| **High cut** | 1 to 20 kHz, where it's off | Off | Takes highs out of the reverb, 12 dB per octave |
| **Width** | 0 to 200% | 100% | How far apart the reverb's left and right are. 0% is mono. Does nothing on a mono track |
| **Mix** | 0 to 100% | 100% | The reverb against the dry sound |
| **Output** | −24 to +24 dB | 0 dB | The output level |

## Good to know

- **Ten seconds is the most it plays,** enough for a cathedral. A longer response is cut there, with a short fade.
- The built-in rooms have no direct sound in them: that's the dry sound, from **Mix**.
- With nothing loaded, the sound passes through. **Output** still changes its level.
- **Decay** can only shorten a response. For a longer reverb, turn **Size** up or load a longer one.
- **Size** takes a moment to follow on a long response, so it isn't made for automation.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at
  most once a day the plugin asks GitHub for the latest release, sending your IP address and the
  plugin's version. It only links to the release page.
- On Linux, the file dialog uses the XDG desktop portal, which GNOME, KDE and most other desktops
  provide.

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

On a Mac, the shared scripts build the Audio Unit:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p convolution_reverb --lib
```

The decisions behind the design are recorded in [`docs/adr/`](docs/adr).

## Releases

[Every release](https://github.com/hamelatoire-plugins/open-plugins/releases?q=open-convolution-reverb) is
built from this repository, by a release label on a merged pull request
([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
