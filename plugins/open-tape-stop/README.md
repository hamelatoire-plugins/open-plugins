# Open Tape Stop

A tape stop for bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Switch on **Stop** and the sound slows to a halt, its pitch falling with it, like a tape machine
being braked. Switch it off and the tape spins back up to the live sound.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Stop** | On or off | Off | On stops the tape. Off spins it back up |
| **Stop time** | 0.2 to 4 s | 1.5 s | How long the tape takes to halt |
| **Curve** | 0 to 1 | 0.3 | The shape of the stop. 0 slows down evenly. Higher values hold the speed up for longer, then drop it quickly |
| **Spin-up time** | 0.1 to 2 s | 0.6 s | How long it takes to get back to speed |
| **Output** | −24 to +12 dB | 0 dB | The output level |

## Good to know

- While the tape is stopped, the output is silent. What you play during that time isn't heard later.
- Once the tape has caught up, with **Stop** off and **Output** at 0 dB, the sound passes bit for
  bit.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p tape-stop --release
```

This writes `target/bundled/OpenTapeStop.vst3` and `OpenTapeStop.clap`. There's also a standalone
app:

```sh
cargo run -p tape-stop --release --bin tape-stop-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p tape-stop --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-tape-stop-design.md`](docs/adr/0001-tape-stop-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
