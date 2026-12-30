# Open Metronome

A metronome that follows your host's tempo, time signature and song position, in VST3 and CLAP
formats (plus an Audio Unit on macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![The window, with a bar of four beats: an accent, a normal beat, a quiet one and a rest](docs/screenshots/plugin.png)

## What it does

Put it on a track and press play: it clicks on every beat, with an accent on the first beat of the
bar. It keeps its place when you loop, jump around the song or change the tempo or time signature.
It can also run at a tempo of its own, while the host is stopped or all the time.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Click** | On or off | On | Turns the clicks on and off |
| **Beats** | Accent, Normal, Quiet or Off, for each beat | Accent on beat 1, the rest Normal | Click a beat in the window for its next setting, right-click for the one before |
| **Follow** | Host; Host, then own; Own | Host | **Host** clicks only while the host plays. **Host, then own** also clicks while it's stopped, at the plugin's own tempo. **Own** ignores the host |
| **Clicks per beat** | 1 to 4 | 1 | Adds clicks between the beats |
| **Sound** | Click, Beep, Wood, Noise | Click | What the clicks sound like |
| **Output** | Input and click, Click only | Input and click | Whether the track's own sound comes through too |
| **Level** | −60 to 0 dB | −12 dB | How loud an accent is. A normal beat is 4 dB quieter, and a quiet one 14 dB |
| **Pan** | Left to right | Centre | Moves the clicks, not the input |
| **Subdivision** | −30 to 0 dB | −10 dB | How loud the clicks between the beats are, compared with an accent |
| **Own tempo** | 20 to 400 BPM | 120 BPM | The tempo of the plugin's own clock |
| **Own beats** | 1 to 16 | 4 | The beats in a bar of its own clock |

## Good to know

- **Take it off, or turn Click off, before you export.** The clicks are part of the track's sound.
- A beat is the lower number of the time signature, so 6/8 has six beats. For a feel of two, make
  beats 1 and 4 accents and the others quiet or off.
- Turning a beat off leaves the clicks between the beats playing.
- In a bar of more than 16 beats, the beats after the 16th are normal ones.
- There's no count-in of its own: use the host's. If the host plays a pre-roll before the song, the
  clicks follow it.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at
  most once a day the plugin asks GitHub for the latest release, sending your IP address and the
  plugin's version. It only links to the release page.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p metronome --release
```

This writes `target/bundled/OpenMetronome.vst3` and `OpenMetronome.clap`. There's also a standalone
app, which plays as a host would, at the tempo you give it:

```sh
cargo run -p metronome --release --bin metronome-standalone -- --tempo 100
```

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p metronome --lib
```

The design is in [`docs/adr/`](docs/adr/).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
