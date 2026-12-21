# Open MIDI Humanizer

A MIDI humanizer, in VST3 and CLAP formats (plus an Audio Unit on macOS), written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug). It puts a little life into programmed
MIDI: each note's velocity moves by a seeded amount, so a sequenced part stops sounding
machine-made, and the same seed plays the same way every time.

**Status: early skeleton.** Today it has the **Velocity** control (how far each note moves
either way, in MIDI steps, up to 40) and **Seed**, and a **Bypass**. Timing and length jitter
are planned: see [ADR 0003](docs/adr/0003-velocity-first-timing-late-only.md).

## Build

```sh
cargo test --lib                                  # the jitter's tests
cargo xtask bundle midi_humanizer --release       # target/bundled/
```

Licence: GPL-3.0-or-later ([COPYING](COPYING)).
