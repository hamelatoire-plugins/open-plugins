# Open Granular Delay

A granular delay for bass, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** It's an early skeleton. There's nothing to download yet, and the controls
can still change. It has no window yet, so the host shows its generic controls.

## What it does

Nothing you can hear yet. **The sound passes through unchanged:** the grain engine is designed but
not built.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Mix** | 0 to 100% | 0% | Does nothing yet |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p granular_delay --release
```

This writes `target/bundled/GranularDelay.vst3` and `GranularDelay.clap`. There's also a standalone
app:

```sh
cargo run -p granular_delay --release --bin granular-delay-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p granular_delay --lib
```

The design, and what's still planned, is in
[`docs/adr/0002-granular-delay-design.md`](docs/adr/0002-granular-delay-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
