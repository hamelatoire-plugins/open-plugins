# Open Granular Delay

A free, open-source granular delay and texture plugin (VST3 and CLAP) for bass, in Rust with nice-plug and egui.

**Status:** skeleton. The parameters exist and the plugin passes audio through unchanged. The grain engine is next: see [the design note](docs/adr/0002-granular-delay-design.md).

## Build

```sh
cargo test --lib
cargo xtask bundle granular_delay --release
cargo run --release --bin granular-delay-standalone -- --input-device ""
```

## Licence

GPL-3.0-or-later, see [COPYING](COPYING).
