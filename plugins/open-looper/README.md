# Open Looper

A looper, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

It doesn't loop yet. **The sound passes through, with a gain.** Recording, overdubbing, playing,
undo and the sync to the host's tempo are designed but not built.

Stereo only. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Gain** | −24 to +6 dB | 0 dB | The output level |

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

The design, and what's still planned, is in
[`docs/adr/0001-looper-design.md`](docs/adr/0001-looper-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
