# Open Rotary Speaker

A rotary speaker for bass, in VST3 and CLAP formats (plus an Audio Unit on macOS), written in Rust
with [nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change.

## What it does

A crossover sends the highs to a spinning horn and the lows to a bass rotor. The horn swings in
level and pitch, and the rotor swings the lows gently in level. In stereo, the two sides swing
opposite each other. The lows never go through the horn's delay, so the low end stays solid.

Mono or stereo. No latency. The window has every control and a picture of the horn turning, and it
can be resized.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Speed** | Stop, Slow or Fast | Slow | The horn turns 0.8 times a second on Slow and 6.5 on Fast. The bass rotor turns at 70% of that |
| **Horn** | 0 to 100% | 60% | How far the horn swings |
| **Bass rotor** | 0 to 100% | 15% | How far the lows swing |
| **Crossover** | 120 to 800 Hz | 250 Hz | Where the bass rotor hands over to the horn |
| **Mix** | 0 to 100% | 100% | The effect against the dry sound |
| **Output** | −24 to +12 dB | 0 dB | The output level |

## Good to know

- A change of speed takes a few seconds, as the rotors spin up or slow down. The bass rotor is the
  slower one.
- The sound changes a little even with **Horn** and **Bass rotor** at 0%: the crossover shifts its phase
  and the highs come 2.5 ms late. Only **Mix** at 0% leaves it untouched.
- The update check is off by default. Turn on **Check for updates** in the **Updates** menu, and at
  most once a day the plugin asks GitHub for the latest release, sending your IP address and the
  plugin's version. It only links to the release page.

## Building

From the root of the repository:

```sh
cargo xtask bundle -p rotary --release
```

This writes `target/bundled/OpenRotarySpeaker.vst3` and `OpenRotarySpeaker.clap`. There's also a
standalone app:

```sh
cargo run -p rotary --release --bin rotary-standalone -- --input-device ""
```

An empty `--input-device` lists the available inputs. Pass one of the names to play through it.

The shared scripts build the Audio Unit, the installers for Windows and macOS and the Linux packages:
[`packaging/README.md`](../../packaging/README.md) says how to run them.

## Tests

```sh
cargo test -p rotary --lib
```

The design, and what's still planned, is in
[`docs/adr/0001-rotary-speaker-design.md`](docs/adr/0001-rotary-speaker-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
