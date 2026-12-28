# Open Auto Gain

An automatic gain that keeps the level after your effects as loud as the signal before them, in VST3
and CLAP formats, written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Turning on a drive, an amp or a fuzz then changes the tone and not the volume. Put the plugin after
the effects, and send the signal from before them to its **Dry reference** sidechain input. It
compares the two over 200 ms and corrects the level by up to 18 dB either way. It's the auto gain
from [Open Bass Pedalboard](../open-bass-pedalboard).

- It turns down by up to 24 dB a second and up by only 6 dB a second.
- It holds its gain when the dry signal is under −50 dBFS, when the effects' output is more than 40
  dB under it, and while the level falls fast. So tails, mutes and swells aren't pumped up.

Mono or stereo, with a sidechain of the same width. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Auto gain** | On or off | On | Matches the level. Off, the gain returns to 0 dB |

## Good to know

- **It needs the sidechain.** With nothing sent to **Dry reference**, the gain stays where it is,
  which is 0 dB on a fresh start.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p auto_gain --release
```

This writes `target/bundled/AutoGain.vst3` and `AutoGain.clap`. There's also a standalone app:

```sh
cargo run -p auto_gain --release --bin auto-gain-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

## Tests

```sh
cargo test -p auto_gain --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-port-of-the-pedalboards-auto-gain.md`](docs/adr/0001-port-of-the-pedalboards-auto-gain.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
