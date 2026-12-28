# Open Sidechain Ducker

A sidechain ducker that makes room in a bass for a kick or a vocal, in VST3 and CLAP formats,
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Instead of turning the whole bass down, it cuts one band, and only while the other instrument plays.
Put it on the bass and send the kick or the vocal to its **Sidechain** input. The cut stays at or
above 150 Hz, so the bass keeps its fundamental.

Mono or stereo, with a sidechain of the same width. In stereo, the louder side of the sidechain sets
the cut for both. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Frequency** | 150 Hz to 1 kHz | 350 Hz | The centre of the cut |
| **Q** | 0.3 to 4 | 1 | The width of the cut. Higher is narrower |
| **Max cut** | 0 to 12 dB | 6 dB | The deepest the cut goes |
| **Threshold** | −60 to 0 dBFS | −30 dBFS | Where the cut starts. It's at its deepest 12 dB above this |
| **Attack** | 0.5 to 50 ms | 5 ms | How fast the cut comes in |
| **Release** | 20 ms to 1 s | 150 ms | How fast it goes away |
| **Mix** | 0 to 100% | 100% | The ducked sound against the dry one |

## Good to know

- **With nothing sent to the sidechain, the main input makes the cut:** the bass ducks itself. The
  plugin can't tell a sidechain that isn't connected from one that is silent. So the main input also
  makes the cut until the sidechain's first sound, for example in an intro before the kick comes in.
  After that, only the sidechain does.
- If you disconnect the sidechain, the main input takes over again once the host restarts the plugin.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p sidechain_ducker --release
```

This writes `target/bundled/SidechainDucker.vst3` and `SidechainDucker.clap`. There's also a
standalone app:

```sh
cargo run -p sidechain_ducker --release --bin sidechain-ducker-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p sidechain_ducker --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-make-room-ducker-design.md`](docs/adr/0001-make-room-ducker-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
