# Open Amp Drive

An amp-style drive with a tone stack, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

A soft clipper with a fixed bias, so it adds even harmonics, then a speaker-like low-pass at 6 kHz
and the tone controls. Clean bass can run beside it. It's ported from [Open Bass
Pedalboard](../open-bass-pedalboard).

Mono or stereo. The clipper runs at twice the sample rate, to keep high notes and high drive clean of
aliasing. That takes 3 samples (0.06 ms at 48 kHz), always, and the host is told.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **On** | On or off | On | Off, the sound passes bit for bit, 3 samples late |
| **Drive** | 0 to 100% | 40% | The gain into the clipper, from 1x to 60x |
| **Blend** | 0 to 100% | 35% | Clean bass beside the drive |
| **Tight** | 0 to 100% | 100% | Cuts the bass before the clipper, by up to 6 dB, and puts it back after |
| **Bass** | −24 to +24 dB | 0 dB | A shelf at 80 Hz |
| **Bass 40 Hz** | On or off | Off | Moves the bass shelf to 40 Hz |
| **Mid** | −24 to +24 dB | 0 dB | A peak at 500 Hz |
| **Mid 1 kHz** | On or off | Off | Moves the mid peak to 1 kHz |
| **Treble** | −24 to +24 dB | 0 dB | A shelf at 2.5 kHz |
| **Presence** | −24 to +24 dB | 0 dB | A peak at 5 kHz |
| **Level** | −24 to +24 dB | 0 dB | The output level |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_amp_drive --release
```

This writes `target/bundled/OpenAmpDrive.vst3` and `OpenAmpDrive.clap`. There's also a standalone
app:

```sh
cargo run -p open_amp_drive --release --bin amp-drive-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p open_amp_drive --lib
```

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
