# Open Vocoder

A bass vocoder, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls
can still change.

![The window: a voice's bands shaping the carrier, the input's own lows, and the controls](docs/screenshots/plugin.png)

## What it does

It makes a synthesiser speak with your playing. The sound you put in, a bass or a voice, is split
into 16 bands from 100 Hz to 8 kHz, and the level of each band sets the level of the same band in a
built-in carrier: a saw, noise, or both. The carrier gives the pitch and the input gives the words.

Below the **Clean lows** frequency you hear the input itself, so a bass keeps its low end.

There's nothing to connect: no sidechain and no MIDI. When the input stops, so does the carrier.

Mono or stereo. No latency: at a mix of 0% the sound passes through untouched.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Mix** | 0 to 100% | 100% | The vocoder against the input, above the clean lows. The lows stay in at every mix |
| **Output** | −30 to +12 dB | 0 dB | The output level |
| **Carrier** | Saw, Noise, Saw and noise | Saw | What the input shapes. Noise sounds like a whisper |
| **Carrier pitch** | 40 to 400 Hz | 110 Hz | The saw's pitch. Noise has none |
| **Attack** | 1 to 50 ms | 5 ms | How fast each band opens. Slower softens the start of a note |
| **Release** | 5 to 500 ms | 40 ms | How fast each band closes. Shorter is clearer, longer runs the sounds together |
| **Clean lows** | 80 to 250 Hz | 150 Hz | Below this you hear the input, not the carrier |

## The window

The graph has a column for each band above **Clean lows**. The white line is the voice's level there, the
grey column the carrier alone, and the pink bar what the voice makes of the carrier. Where the bar stays
well below the line, the carrier has little in that band: lower its pitch, or add noise. In blue, below the
crossover, is the input's own low end, which stays. The bands are drawn before **Mix** and **Output**.

Above the graph is whether a voice is arriving, only lows, or nothing.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p vocoder --release
```

This writes `target/bundled/OpenVocoder.vst3` and `OpenVocoder.clap`. There's also a standalone app:

```sh
cargo run -p vocoder --release --bin vocoder-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p vocoder --lib
```

The design is in
[`docs/adr/0001-bass-vocoder-design.md`](docs/adr/0001-bass-vocoder-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
