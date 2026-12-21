# Open Spring Reverb

A spring reverb in VST3 and CLAP formats, written in Rust with nice-plug. This is the
skeleton: the plugin passes audio and has its parameters, and the spring engine follows in
later pull requests. The design, and why the low end stays dry, is in
[ADR 0001](docs/adr/0001-spring-reverb-design.md).

## Build

```sh
cargo test --lib                                  # the engine and the plugin tests
cargo xtask bundle spring --release               # target/bundled/OpenSpringReverb.vst3 and .clap
cargo run --release --bin spring-standalone -- --input-device ""
```

Licensed under GPL-3.0-or-later (see COPYING).
