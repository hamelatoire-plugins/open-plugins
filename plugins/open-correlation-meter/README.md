# Open Correlation Meter

A stereo correlation and true-peak meter, in VST3 and CLAP formats (plus an Audio Unit on macOS),
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

<img src="docs/screenshots/plugin.png" alt="Open Correlation Meter with a bass playing: a correlation of +0.91 as a bar from the centre towards mono, and under it the true peaks of the left and right channels with their highest values" width="640">

**Status: unreleased.** There's nothing to download yet.

## What it shows

- **Correlation**, over 300 ms: how alike the left and right channels are.

  | Reading | What it means |
  | --- | --- |
  | +1 | Mono: both channels are the same |
  | 0 | Unrelated channels, or only one of them playing |
  | Below 0 | The channels work against each other, and part of the sound cancels out in mono |
  | −1 | One channel is the other inverted: nothing is left in mono |

- **True peak** of each channel, in dBTP: how high the signal goes between its samples, which a plain
  peak meter misses. The bars show it now, and the lines and numbers the highest so far.

Peaks over −1 dBTP turn red, because converting to MP3 or AAC can make them clip. **Reset peaks**
forgets the highest ones. Nothing else does while the plugin is loaded, so you can play a song and
read them after.

Stereo only. The sound passes through unchanged, with no latency. It measures with the window closed
too. The window can be resized.

<img src="docs/screenshots/plugin-over.png" alt="The same window with a sound that is opposite on each channel: a negative correlation, marked Cancels in mono, and peaks marked Over −1 dBTP, all in red" width="640">

## Updates

The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at
most once a day the plugin asks GitHub for the latest release, sending your IP address and the
plugin's version. It only links to the release page.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p correlation --release
```

This writes `target/bundled/OpenCorrelationMeter.vst3` and `OpenCorrelationMeter.clap`. There's also
a standalone app:

```sh
cargo run -p correlation --release --bin correlation-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p correlation --lib
```

They check the correlation against sines a known angle apart, and the true peak against EBU Tech
3341's test tones. The design is in
[`docs/adr/0001-correlation-and-true-peak-design.md`](docs/adr/0001-correlation-and-true-peak-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
