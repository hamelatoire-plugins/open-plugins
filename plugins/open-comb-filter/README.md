# Open Comb Filter

A comb filter and resonator for bass, in VST3 and CLAP formats (plus Audio Unit on macOS),
written in Rust with [nice-plug](https://codeberg.org/RustAudio/nice-plug). A delay tuned to a
note rings that note and its harmonics back, through a damping low-pass and a DC block, with
the dry signal mixed in so the fundamental stays solid.

This is a skeleton. The DSP core and the plugin wiring build and are tested; the editor, the
presets and the installers are not done yet. See [docs/design.md](docs/design.md) for the
design, the bass rules and the open questions.

## Build

```sh
cargo test --lib                                # the comb's tests
cargo xtask bundle comb-filter --release        # VST3 and CLAP in target/bundled
cargo run --release --bin comb-filter-standalone -- --input-device ""
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
