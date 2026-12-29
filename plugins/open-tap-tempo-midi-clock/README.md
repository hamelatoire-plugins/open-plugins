# Tap Tempo Clock

A tap tempo that sends MIDI clock, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: unreleased.** There's nothing to download yet, and the controls can still change. It has
no window yet, so the host shows its generic controls.

## What it does

Tap a tempo, and it sends MIDI clock at that tempo, with Start and Stop, so that drum machines and
synths follow it. It can also follow the host's tempo and song position instead.

Where the clock can go depends on the format:

| Format | Sends MIDI clock |
| --- | --- |
| **Standalone app** | Yes, to any MIDI port |
| **CLAP** | Yes, but some hosts may not pass it on to a device. Not tried in one yet |
| **VST3** | **No.** VST3 has no message for a clock tick, so this version sends nothing |

To tap, play any MIDI note, or turn the Tap control on. It takes two taps to make a tempo, and it
averages the last five. The clock runs while the host plays. The standalone app always plays.

The sound passes through unchanged. Stereo only. No latency.

## Controls

| Control | Range | Default | What it does |
| --- | --- | --- | --- |
| **Tempo** | 30 to 300 BPM | 120 BPM | The tempo until you tap one. Moving it replaces the tapped tempo |
| **Tap** | On or off | Off | Each time it turns on is a tap |
| **Source** | Tap or Host | Tap | Tap uses the taps or the Tempo control. Host follows the host's tempo and song position |
| **Bypass** | On or off | Off | Stops the clock |

## Building

From the root of the repository:

```sh
cargo xtask bundle -p tap_tempo_clock --release
```

This writes `target/bundled/Tap Tempo Clock.vst3` and `Tap Tempo Clock.clap`. There's also a
standalone app:

```sh
cargo run -p tap_tempo_clock --release --bin tap-tempo-clock-standalone -- --midi-input "" --midi-output ""
```

Empty names list the available MIDI ports. Pass the names of the pad or keyboard you tap on, and of
the device that follows. Add `--period-size 64` for the steadiest clock: a tick can be off by up to
one audio block, which is 11 ms at the default size and 1.3 ms at 64.

## Tests

```sh
cargo test -p tap_tempo_clock --lib
```

The design is in [`docs/adr/0001-design.md`](docs/adr/0001-design.md).

## Releases

There are none yet. Releases are built from this repository, by a release label on a merged pull
request ([ADR 0008](../../docs/adr/0008-per-plugin-releases-from-one-repository.md)).

## Licence

GPL-3.0-or-later; see [`COPYING`](COPYING).
