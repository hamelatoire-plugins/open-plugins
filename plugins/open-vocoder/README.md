# Open Vocoder

A bass vocoder, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

There's no vocoder yet. **The sound passes through, with an output level.** The filter bank and its
built-in carrier are designed but not built.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Output** | −30 to +12 dB | 0 dB | The output level |
| **Mix** | 0 to 100% | 100% | Does nothing yet |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p vocoder --release
```

This writes `target/bundled/OpenVocoder.vst3` and `OpenVocoder.clap`. There's also a standalone app:

```sh
cargo run -p vocoder --release --bin vocoder-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p vocoder --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-bass-vocoder-design.md`](docs/adr/0001-bass-vocoder-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
