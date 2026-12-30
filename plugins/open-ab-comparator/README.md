# Open A/B Comparator

A level-matched A/B switch between a track and its sidechain, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

![The window: B is heard, turned up 8 dB to match A](docs/screenshots/plugin.png)

## What it does

It switches between two sounds at the same loudness, so the louder one doesn't win just for being
louder. **A** is the track the plugin is on. **B** is whatever you send to its sidechain: a reference
song, another mix, or the same track before its effects.

B is turned to A's loudness, by up to 24 dB either way. A is never changed.

Stereo only. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Compare** | A or B | A | Which of the two you hear |
| **Level Match** | On or off | On | Turns B to A's loudness. Off, you hear B at its own level |

## The window

The large buttons switch between A and B. The bars are how loud each is, and the arrow is where the match takes
B. Beside the switch is what B is turned by now, and why: matched, off, at its limit, kept through a pause, or
not measured yet because one of them is silent.

## Good to know

- **Route a track to the plugin's sidechain first,** as you would for a compressor. With nothing there,
  B is silent.
- To judge an effect, put the plugin after it, and send the track from before the effect to the
  sidechain.
- Both are measured while they play, whichever you hear. The match follows the last 3 seconds or so,
  and a pause in either keeps it.
- The loudness is weighted as in a loudness meter, so deep lows count less.
- Turning up a quiet B can take its peaks over 0 dB.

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

The decisions are in [`docs/adr/`](docs/adr), and what's still planned is in
[`docs/design.md`](docs/design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
