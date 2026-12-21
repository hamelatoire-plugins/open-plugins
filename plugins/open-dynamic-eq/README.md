# Open Dynamic EQ

A dynamic EQ plugin (VST3 and CLAP) in Rust, built with nice-plug. One band now: a bell at a chosen frequency whose gain follows its own level. In Cut mode it turns down when the band is loud; in Boost mode it turns up when the band is quiet. The band goes down to 25 Hz for bass.

**Status: skeleton.** The DSP and its tests are in place. There is no editor, installer, AU build or CI yet. See [docs/adr/0001-dynamic-eq-design.md](docs/adr/0001-dynamic-eq-design.md) for the design and the open questions.

## Build and test

```sh
cargo test --lib
cargo xtask bundle dynamic_eq --release
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
