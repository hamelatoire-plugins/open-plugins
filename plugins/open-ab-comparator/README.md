# Open A/B Comparator

A level-matched A/B switch, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

You switch **Compare** between A and B, and the plugin turns the state you hear up or down so both
are equally loud. It remembers the last loudness it measured in each state.

It has one input, so it doesn't hold two sounds itself. Automate **Compare** together with the
change you want to judge.

Stereo only. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Compare** | A or B | A | Which state you're listening to |
| **Level Match** | On or off | On | Matches the loudness of A and B, by up to 24 dB either way |

## Good to know

- **Play both states before you judge.** Nothing is matched until A and B have both been heard: until
  then, the sound passes at its own level.
- A pause doesn't count: each state keeps the loudness it last had.
- The loudness is a plain average (RMS) of each block the host sends, so the gain moves from block
  to block.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_ab_comparator --release
```

This writes `target/bundled/OpenABComparator.vst3` and `OpenABComparator.clap`.

## Tests

```sh
cargo test -p open_ab_comparator --lib
```

The design, and what's still planned, is in [`docs/design.md`](docs/design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
