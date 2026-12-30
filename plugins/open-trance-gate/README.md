# Open Trance Gate

A trance gate for bass, in time with the host, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![The window: the gate over one bar, the slicer's eighths, and the controls](docs/screenshots/plugin.png)

## What it does

It chops the sound into a rhythm, with a choice of six patterns. The edges are smoothed so it doesn't
click. Before the gate, a slicer can play the bar's eighth notes in another order. A way to keep the
lows is planned.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Pattern** | Straight, Dotted, Triplet, Swing, Offbeat, Gallop | Straight | The rhythm the gate opens in |
| **Slicer** | Off, Repeat, Double, Shuffle, Turn back | Off | The order the bar's eighth notes play in |
| **Depth** | 0 to 100% | 100% | How far the closed steps drop. 100% is silent |
| **Edge** | 0.5 to 20 ms | 3 ms | How softly the gate opens and closes |

### Patterns

One beat each, `x` open and `.` closed, except Dotted, which is a whole 4/4 bar:

| Pattern | Steps | Rhythm |
| --- | --- | --- |
| **Straight** | `x.x.` | Eighth notes |
| **Dotted** | `xx.xx.xx.xx.x.x.` | Notes of three sixteenths, across the beat |
| **Triplet** | `x.x.x.` | Three notes a beat |
| **Swing** | `xx..x.` | Eighth notes, with every second one late |
| **Offbeat** | `..xx` | Closed on the beat, open after it |
| **Gallop** | `xxx.x.x.` | An eighth, then two sixteenths |

### Slicer orders

Which of the bar's eighth notes plays in each place:

| Order | Plays |
| --- | --- |
| **Repeat** | 1 1 3 3 5 5 7 7 |
| **Double** | 1 2 1 2 5 6 5 6 |
| **Shuffle** | 1 2 2 1 3 5 4 6 |
| **Turn back** | 1 2 3 4 4 3 2 1 |

## The window

The graph is one bar of the song: the pattern's open steps, the gate's level over them, and a line where the
song is. Under it is which of the bar's eighths plays in each place, in amber where it's an earlier one. **live**
is a place whose earlier eighth wasn't heard, so the sound passes there. Beside the knobs is the gate opening and
closing, close enough to see its **Edge**.

## Good to know

- **It only works while the host plays.** With the transport stopped, the sound passes.
- Patterns and orders start again at every bar line, in any time signature. In 3/4 they are cut short.
- **The slicer only repeats what it has just heard,** so it adds no latency. If playback starts in the
  middle of a bar, a slice from before that point plays the live sound instead. So does one from
  too far back below 40 BPM.
- To use the slicer without the gate, set Depth to 0%.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p trance-gate --release
```

This writes `target/bundled/OpenTranceGate.vst3` and `OpenTranceGate.clap`. There's also a
standalone app:

```sh
cargo run -p trance-gate --release --bin trance-gate-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p trance-gate --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-trance-gate-design.md`](docs/adr/0001-trance-gate-design.md), and the slicer's in
[`docs/adr/0002-slicer-that-only-looks-back.md`](docs/adr/0002-slicer-that-only-looks-back.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
