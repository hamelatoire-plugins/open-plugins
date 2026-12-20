# Tap Tempo Clock

A plugin that takes a tempo from your taps and sends it out as MIDI clock. **Status: skeleton.**
The tap and clock maths are written and tested; the MIDI output isn't wired yet. See
[docs/adr/0001-design.md](docs/adr/0001-design.md) for the design and the open question on how
the clock leaves the plugin.

## Building

```sh
cargo test --lib
cargo xtask bundle tap_tempo_clock --release
```

Licence: GPL-3.0-or-later (see [COPYING](COPYING)).
