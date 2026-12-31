# Open Oscilloscope

An oscilloscope that holds the waveform still, in VST3 and CLAP formats (plus an Audio Unit on
macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

**[Download](https://hamelatoire-plugins.github.io/open-oscilloscope/#download)** the latest release for Windows, macOS and Linux.

![Two takes of a bass note, held still by the pitch](docs/screenshots/plugin-pitch.png)

## What it does

It shows the shape of the wave, over a few milliseconds or a few beats, and holds it still so you can
read it. The sidechain is drawn over the track, in time with it, to compare two signals: a DI and an
amp, a kick and a bass, or a sound before and after an effect.

Three things can hold the picture:

- **Pitch:** it starts at the same place in every period of the note.
- **Level:** it starts where the sound crosses a level, for drums and other hits.
- **Tempo:** every beat is drawn at its place in the song, over the last time round.

Mono or stereo. The sound passes through untouched, with no latency.

![Drums and a bass over four beats, held by the song's tempo](docs/screenshots/plugin-tempo.png)

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Hold still by** | Pitch, Level or Tempo | Pitch | What holds the picture |
| **of the** | Track or Sidechain | Track | Where the pitch or the level is looked for |
| **Show** | Mid, Left, Right or Side | Mid | The part of a stereo signal that's drawn, for both signals |
| **Time** | 1 ms to 1 s | 20 ms | How much sound the picture shows, with **Pitch** and **Level** |
| **Beats** | ¼, ½, 1, 2, 3, 4 or 8 | 1 | How many beats it shows, with **Tempo** |
| **Level** | −100 to 100% | 0% | The level that starts the picture, with **Level**. 100% is full scale |
| **Rising**, **Falling** | | Rising | Whether the sound crosses it on the way up or down |
| **Track**, **Sidechain** | 0 to 48 dB | 0 dB | Magnifies each one in the picture. The scale at the left is the track's |
| **Show sidechain** | On or off | On | Draws the sidechain |
| **Pause** | | | Freezes the picture. The sound goes on |

## Good to know

- The line at the top right of the picture says what holds it, or why nothing does.
- **Pitch** follows one note at a time, from 25 Hz to 1.5 kHz. With drums, noise or a chord, the picture
  starts where the sound crosses zero instead, and moves more.
- **Level** keeps a hit in the picture until the next one, for up to 2 seconds. Then it shows the newest
  sound as it comes.
- With **Tempo**, what's right of the moving line is from the time before, and dimmer. When the song is
  stopped, the beats run on by themselves.
- Set **Level** a little under the hit's peak. Too low, and the hit's tail starts a picture too.
- Two signals drawn apart are apart in time. Zoom in with **Time**, and read the distance at the bottom.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at
  most once a day the plugin asks GitHub for the latest release, sending your IP address and the
  plugin's version. It only links to the release page.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p oscilloscope --release
```

This writes `target/bundled/OpenOscilloscope.vst3` and `OpenOscilloscope.clap`. There's also a
standalone app, without a sidechain:

```sh
cargo run -p oscilloscope --release --bin oscilloscope-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to see it.

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p oscilloscope --lib
```

How the picture is held and drawn is in
[`docs/adr/0001-hold-the-waveform-still.md`](docs/adr/0001-hold-the-waveform-still.md).

## Releases

[Every release](https://github.com/hamelatoire-plugins/open-plugins/releases?q=open-oscilloscope) is
built from this repository, by a release label on a merged pull request
([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
