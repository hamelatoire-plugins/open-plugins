# Open Arpeggiator

A MIDI arpeggiator, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

Nothing you can hear yet. The plugin takes MIDI and tracks up to 16 held keys, and its controls are
there, but **it sends no notes**. The rate, the sync to the host's tempo, MIDI thru and the rest are
planned in the design.

It's a MIDI effect: its audio output is silent, or absent in hosts that accept that.

## Controls

None of these do anything until the plugin sends notes.

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Direction** | Up, Down, Up-down, As played or Random | Up | The order of the notes |
| **Octaves** | 1 to 4 | 1 | How many octaves the pattern covers |
| **Gate** | 5 to 100% | 50% | The length of each note |
| **Bypass** | On or off | Off | The host's bypass |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p arpeggiator --release
```

This writes `target/bundled/Arpeggiator.vst3` and `Arpeggiator.clap`. There's also a standalone app:

```sh
cargo run -p arpeggiator --release --bin arpeggiator-standalone -- --midi-input ""
```

An empty `--midi-input` lists the available MIDI inputs. Pass one of the names, and a
`--midi-output`, to use it.

## Tests

```sh
cargo test -p arpeggiator --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-arpeggiator-design.md`](docs/adr/0001-arpeggiator-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
