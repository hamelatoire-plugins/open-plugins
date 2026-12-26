# Open Looper

A tempo-synced looper plugin in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug) and egui.

**Status: skeleton.** The plugin builds and passes audio through with an output gain. The loop
engine (record, overdub, play, undo, tempo sync) is designed in
[docs/adr/0001-looper-design.md](docs/adr/0001-looper-design.md) and not yet built.

## Building

```sh
cargo xtask bundle looper --release    # target/bundled/OpenLooper.vst3 and .clap
cargo test --lib
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
