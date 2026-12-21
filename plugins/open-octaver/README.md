# Open Octaver

A bass octaver in VST3 and CLAP formats, written in Rust with nice-plug: one octave down, two
down and one up, tracked so a pick click or a second harmonic doesn't flip the octave, a chord
follows its lowest note, and a level gate closes the octaves when the note has gone. It's the
octaver from [Open Bass Pedalboard](https://github.com/hamelatoire-plugins/open-bass-pedalboard),
ported as a stand-alone plugin. The design and the measurements are in
[ADR 0030](docs/adr/0030-octaver-tracking-research.md).

Status: skeleton. The engine and its tests are ported; the editor is not built yet, so the
plugin has no window, only the host's generic controls.

## Build

```sh
cargo test --lib
cargo xtask bundle octaver --release   # target/bundled/OpenOctaver.vst3 and .clap
```

GPL-3.0-or-later.
