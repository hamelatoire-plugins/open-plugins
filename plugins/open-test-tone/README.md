# Open Test Tone

A test tone and noise generator, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

It plays a sine, a sweep from 20 Hz to 20 kHz, white noise or pink noise, in place of the sound
coming in or on top of it. Both channels get the same signal.

Mono or stereo. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **On** | On or off | Off | Off, the sound passes bit for bit |
| **Source** | Sine, Sweep, White or Pink | Sine | The signal |
| **Mode** | Replace or Add | Replace | Whether it replaces the input or adds to it |
| **Frequency** | 20 Hz to 20 kHz | 55 Hz | The pitch of the sine |
| **Sweep Time** | 0.5 to 60 s | 10 s | How long one sweep takes. It then starts again |
| **Level** | −60 to 0 dB | −18 dB | The level of the signal |

## Good to know

- **Turn your speakers down first.** **On** brings the signal to its full level in 10 ms.
- The sweep spends the same time on each octave.
- **Level** is the peak of the sine and the sweep. The noises aren't matched to them in loudness.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p open_test_tone --release
```

This writes `target/bundled/OpenTestTone.vst3` and `OpenTestTone.clap`. There's also a standalone
app:

```sh
cargo run -p open_test_tone --release --bin test-tone-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p open_test_tone --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-test-tone-and-noise-design.md`](docs/adr/0001-test-tone-and-noise-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
