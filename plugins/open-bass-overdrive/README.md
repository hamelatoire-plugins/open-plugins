# Open Bass Overdrive

A bass overdrive whose low end stays clean, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

A crossover at 150 Hz sends the lows straight through, and only the highs go into the clipper. A low
string keeps its shape however hard you drive it. It's ported from [Open Bass
Pedalboard](../open-bass-pedalboard).

Mono or stereo. No latency: the clipper is anti-aliased without oversampling.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Overdrive** | On or off | Off | Fades over 10 ms. Off, the sound passes bit for bit |
| **Drive** | 0 to 100% | 50% | The gain into the clipper |
| **Tone** | 0 to 100% | 50% | A low-pass on the driven sound, from 800 Hz to 6 kHz |
| **Lows** | 0 to 100% | 100% | The clean lows under the drive. At 0% the whole sound is driven, as in a plain overdrive |
| **Level** | −24 to +12 dB | 0 dB | The output level |
| **Thin** | On or off | Off | Drives the mids harder than the lows |

## Good to know

- The effect is **off** when you load it. Turn on **Overdrive** first.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_bass_overdrive --release
```

This writes `target/bundled/OpenBassOverdrive.vst3` and `OpenBassOverdrive.clap`. There's also a
standalone app:

```sh
cargo run -p open_bass_overdrive --release --bin bass-overdrive-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p open_bass_overdrive --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-port-from-the-bass-pedalboard.md`](docs/adr/0001-port-from-the-bass-pedalboard.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
