# Open Low-End Tools

Four tools for the low end of a bass or a mix, in VST3 and CLAP formats (plus an Audio Unit on
macOS), written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![The window: a graph of the low end over one panel for each tool](docs/screenshots/low-end-tools.png)

## What it does

- **Rumble Filter** takes out what's below the notes.
- **Sub** adds a sine an octave below the note.
- **Harmonics** adds harmonics of the bass, so a small speaker carries the bass line. They come from
  one note it follows, or from the whole low end.
- **Mono Low End** puts the low end in the centre and leaves the stereo above it.

Each has its own switch, and they run in that order. With all four off, the sound passes bit for bit.

![The window with harmonics from the low end: a row of their own controls under the graph](docs/screenshots/whole-low-end.png)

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
| **Level** | −24 to +12 dB | 0 dB | Their level. At 0 dB the note's first is 6 dB below its fundamental |
| **Note / Low End** | One or the other | Note | What they're made from: the lowest note, or everything below a frequency |
| **Mono Low End** | On or off | Off | Switches the mono sum. It does nothing on a mono track |
| **Below** | 40 to 300 Hz | 120 Hz | The sound below this is mono |

With **Low End**, the harmonics have a row of their own:

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **From** | 40 to 300 Hz | 120 Hz | They're made from everything below this |
| **Limit** | −24 to 0 dB | 0 dB | Holds the low end's peaks under this, before the harmonics are made |
| **Low End** | None, or up to 0 dB | 0 dB | The level of the original low end |
| **Tone** | 0 to 100% | 50% | From tight, for speakers with some bass, to rich, for ones with none |
| **Low Cut** | Off, or up to 400 Hz | Off | Takes out the lowest of the harmonics |
| **Expand** | 0 to 100% | 0% | Lets them fall faster than the note, so its attack stands out |
| **Invert** | On or off | Off | Flips their polarity, for when they thin the low end they're added to |
| **Final Cut** | Off, or up to 200 Hz | Off | A 12 dB per octave low cut over the plugin's whole output |

The graph shows the filters' curve, the part that's mono, the notes, the sub and the harmonics.
There are ten factory presets, and you can save your own.

## Good to know

- **The sub and the note's harmonics follow one note at a time,** from 20 to 300 Hz. In a chord they
  follow the lowest. They're made for held notes: in fast 16ths they lag behind.
- **Use Low End for fast lines, chords, kicks and mixes.** It follows every note. Only close chords at
  the very bottom, such as a low E with the G sharp over it, still sound muddy.
- **The sub under a low E is at 20.6 Hz,** which few speakers play. It's of most use from about D2
  (73 Hz) up, where the sub is above 36 Hz.
- **The harmonics make the sound louder** as well as clearer. They do most for a round, sub-heavy
  bass. A bright one has harmonics of its own.
- **Out-of-phase channels cancel in mono.** The Mono Low End panel shows how much of the low end is
  lost, in yellow from 6 dB.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at
  most once a day the plugin asks GitHub for the latest release, sending your IP address and the
  plugin's version. It only links to the release page.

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

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p low_end_tools --lib
```

The design and its measurements are in
[`docs/adr/0001-four-tools-in-one-plugin.md`](docs/adr/0001-four-tools-in-one-plugin.md) and, for
the harmonics from the low end,
[`docs/adr/0003-harmonics-from-the-whole-low-end.md`](docs/adr/0003-harmonics-from-the-whole-low-end.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
