# Open Correlation Meter

A stereo correlation meter, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window and no controls yet.

## What it does

It measures how alike the left and right channels are: +1 is mono, 0 is unrelated and −1 cancels out
in mono. **There's nothing to read yet:** the plugin works out the correlation over 300 ms, but it
has no window and doesn't send the value to the host. A true-peak reading is planned too.

Stereo only. The sound passes through unchanged, with no latency.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p correlation --release
```

This writes `target/bundled/OpenCorrelationMeter.vst3` and `OpenCorrelationMeter.clap`. There's also
a standalone app:

```sh
cargo run -p correlation --release --bin correlation-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p correlation --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-correlation-and-true-peak-design.md`](docs/adr/0001-correlation-and-true-peak-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
