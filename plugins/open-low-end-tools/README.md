# Open Low-End Tools

Four tools for the low end of a bass or a mix, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![The window: a graph of the low end over one panel for each tool](docs/screenshots/low-end-tools.png)

## What it does

- **Rumble Filter** takes out what's below the notes.
- **Sub** adds a sine an octave below the note.
- **Harmonics** adds harmonics 2, 3 and 4 of the note, so a small speaker carries the bass line.
- **Mono Low End** puts the low end in the centre and leaves the stereo above it.

Each has its own switch, and they run in that order. With all four off, the sound passes bit for bit.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Rumble Filter** | On or off | Off | Switches the filter |
| **Cutoff** | 15 to 40 Hz | 20 Hz | Where the filter is 3 dB down |
| **Slope** | 12 or 24 dB per octave | 12 dB | How steeply it falls below that |
| **Sub** | On or off | Off | Switches the sub |
| **Sub Level** | −24 to +12 dB | −6 dB | The sub's level. At 0 dB it's as loud as the note's fundamental |
| **Harmonics** | On or off | Off | Switches the harmonics |
| **Level** | −24 to +12 dB | 0 dB | Their level. At 0 dB the first is 6 dB below the note's fundamental |
| **Mono Low End** | On or off | Off | Switches the mono sum. It does nothing on a mono track |
| **Below** | 40 to 300 Hz | 120 Hz | The sound below this is mono |

The graph shows the filter's curve, the part that's mono, the note, the sub and the harmonics.
There are seven factory presets, and you can save your own.

## Good to know

- **The sub and the harmonics follow one note at a time,** from 20 to 300 Hz. In a chord they follow
  the lowest. They're made for held notes: in fast 16ths they lag behind.
- **The sub under a low E is at 20.6 Hz,** which few speakers play. It's of most use from about D2
  (73 Hz) up, where the sub is above 36 Hz.
- **The harmonics make the sound louder** as well as clearer. They do most for a round, sub-heavy
  bass. A bright one has harmonics of its own.
- **Out-of-phase channels cancel in mono.** The Mono Low End panel shows how much of the low end is
  lost, in yellow from 6 dB.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p low_end_tools --release
```

This writes `target/bundled/OpenLowEndTools.vst3` and `OpenLowEndTools.clap`. There's also a
standalone app:

```sh
cargo run -p low_end_tools --release --bin low-end-tools-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p low_end_tools --lib
```

The design and its measurements are in
[`docs/adr/0001-four-tools-in-one-plugin.md`](docs/adr/0001-four-tools-in-one-plugin.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
