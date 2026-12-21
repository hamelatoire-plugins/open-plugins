# Open Bass Synth

A monophonic bass synth in VST3 and CLAP, written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug).
It follows the note's pitch and plays one of eleven voices through a filter that the note's dynamics sweep.

**Status: skeleton.** The engine and its tests are ported; the editor, the installers, the Audio Unit
and the release workflow are not yet. See [docs/adr/0001-port-from-the-pedalboard.md](docs/adr/0001-port-from-the-pedalboard.md).

Build and test:

```sh
cargo test --lib
cargo xtask bundle open_bass_synth --release
```

Licence: GPL-3.0-or-later (see [COPYING](COPYING)).
