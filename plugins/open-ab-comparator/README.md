# Open A/B Comparator

A level-matched A/B comparator, in VST3 and CLAP formats, written in Rust with
[nice-plug](https://codeberg.org/RustAudio/nice-plug).

**Status: skeleton.** The audio passes through, and the level matching is in place, but there is
no editor yet and the design's open questions are unresolved. See [`docs/design.md`](docs/design.md).

## Building

```sh
cargo test --lib
cargo xtask bundle open_ab_comparator --release
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
