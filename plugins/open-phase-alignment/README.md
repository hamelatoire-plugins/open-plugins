# Open Phase Alignment

A phase and polarity aligner for two microphones, or a DI and an amp, in VST3 and CLAP formats,
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![The window: both channels before and after Auto lined them up, and the controls](docs/screenshots/plugin.png)

## What it does

Two recordings of one source that don't line up can cancel the low end. Put the first on the left
channel (A) and the second on the right (B). Then hold B back, or flip its polarity, until they add
up. **Auto** finds both for you.

An amp and its cabinet also shift the phase of the lows and hardly touch the rest, which no delay can
undo. **Phase** turns the lows back into step and leaves the highs where they are.

Stereo only, and the two channels stay apart. The latency is always 10 ms, and the host is told.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Delay** | 0 to 10 ms | 0 ms | How far B is held back behind A, to the nearest sample |
| **Invert B** | On or off | Off | Flips B's polarity |
| **Phase** | -180 to 180° | 0° | Turns B's phase at **Phase Frequency**, ahead of A or, below 0, behind it. At 0 it changes nothing |
| **Phase Frequency** | 20 Hz to 1 kHz | 100 Hz | Where the turn is exactly **Phase**. It grows below, up to 180°, and fades out above |
| **Auto** | On or off | Off | Listens to one second of sound, then lines the channels up. Replaces **Delay** and **Invert B** while it's on |

## The window

The graphs are the same 40 ms of both channels before and after, each drawn as high as the other. Under them is
their correlation, from -1 for upside down to +1 for in step, and how much of their level is lost when they're
summed to mono. The row below is the delay, the polarity and the phase in use.

With **Auto** on, its panel says whether it's waiting for sound, listening, or has found nothing yet and why. Once
it has found something, it says what, and how well the two channels match there. That percentage isn't saved with
the session.

## Good to know

- **Auto** holds back whichever channel is early, by up to 10 ms. It searches once and keeps the result,
  which the session saves. To search again, turn it off and on.
- **Auto** changes nothing until it's sure: both channels need sound, from the same source.
- **Delay** can only hold B back. If B is the late one, use **Auto** or swap the channels.
- **Phase** is yours to set, with **Auto** on or off. Line up the time first, then sum the channels to mono
  and turn **Phase** until the lows are at their fullest. An amp's lows are usually ahead of a DI's, so if
  B is the amp, try below 0.
- On a sound that's nearly all lows, **Auto** can pick the wrong delay for a DI and an amp. If **Phase**
  can't bring the lows back after it, set **Delay** and **Invert B** by hand.
- **Phase** never changes the level of either channel. Below 0 it's A that the filter turns.
- The plugin doesn't mix the channels. To hear them add up, sum them to mono after it.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p phase_alignment --release
```

This writes `target/bundled/PhaseAlignment.vst3` and `PhaseAlignment.clap`. There's also a
standalone app:

```sh
cargo run -p phase_alignment --release --bin phase-alignment-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p phase_alignment --lib
```

The design, and what's still planned, is in [`docs/design.md`](docs/design.md). How **Auto** works is in
[ADR 0001](docs/adr/0001-auto-finds-the-delay-and-the-polarity.md), and how **Phase** works in
[ADR 0002](docs/adr/0002-a-first-order-all-pass-turns-the-lows.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
