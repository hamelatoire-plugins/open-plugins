# Open Looper

A looper, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls
can still change.

![The window: an overdub on a loop of two bars, and the controls](docs/screenshots/plugin.png)

## What it does

It records what you play, in whole bars, and plays it round in time with the host. You can stop it,
start it again, and add to it on each pass.

1. Turn **Record** on. While the host plays, recording starts on the next bar line. While it's
   stopped, recording starts at once.
2. The loop plays as soon as it's as long as **Length**. Turn Record off earlier for a shorter one: it
   ends on the next bar line, or on the last one if you're up to half a beat late.
3. Turn Record on while the loop plays, or leave it on, to add to it.
4. Turn **Undo** on to take out what you last added, and **Redo** on to put it back.

The loop follows the song when the host starts or jumps, and goes on when the host stops. If the host's
tempo changes, the loop keeps the length it was recorded at. The longest loop is 60 seconds, so at a slow
tempo it can have fewer bars than Length.

Undo takes out everything added since Record was last turned on, or since the loop was first recorded if
Record stayed on. It goes back one step, and works while you're still adding: Record then does nothing until you
turn it off and on again. Once you add something new, what was undone is gone.

**The loop isn't saved with the session,** only the controls are. It's also lost if the sample rate
changes. What was undone goes with it.

Stereo only. No latency: without a playing loop, and with Gain at 0 dB, the sound passes through
untouched.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Record** | on, off | off | Records a loop if there is none, else adds to the one playing |
| **Play** | on, off | on | Off stops the loop and keeps it |
| **Clear** | on, off | off | Throws the loop away when it's turned on. Turn it off and on again to clear the next one |
| **Undo** | on, off | off | Takes out what was last added when it's turned on. Turn it off and on again to use it again |
| **Redo** | on, off | off | Puts it back when it's turned on |
| **Length** | 1, 2, 4 or 8 bars | 4 bars | The most bars the next loop records |
| **Tempo without a host** | 40 to 240 BPM | 120 BPM | The tempo when the host gives none, in 4/4 |
| **Feedback** | 0 to 100% | 100% | How much of the loop stays on each pass while you add to it |
| **Mix** | 0 to 100% | 50% | The loop against the input while the loop plays. At 50% both are at full level |
| **Gain** | −24 to +6 dB | 0 dB | The output level |

## The window

The graph is the loop, with its bars, its beats and a line where it's playing. What you last added is in
amber, and stays there, darker, once Undo has taken it out. Above it is whether the looper is empty, waiting
for the bar line, recording, playing, overdubbing or stopped.

Under each switch is what pressing it does now. **Undo**, **Redo** and **Clear** go off by themselves when you
press them in the window, so they're ready for the next time.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p looper --release
```

This writes `target/bundled/OpenLooper.vst3` and `OpenLooper.clap`. There's also a standalone app:

```sh
cargo run -p looper --release --bin looper-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p looper --lib
```

The design is in
[`docs/adr/0001-looper-design.md`](docs/adr/0001-looper-design.md), undo in
[`docs/adr/0002-undo.md`](docs/adr/0002-undo.md), and the window in
[`docs/adr/0003-the-window.md`](docs/adr/0003-the-window.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
