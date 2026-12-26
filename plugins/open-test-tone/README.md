# Open Test Tone

A free, open-source test-tone and noise generator plugin (VST3, CLAP and Audio Unit) in Rust,
built with nice-plug. Sine, logarithmic sweep, white and pink noise, in Replace or Add mode,
with zero latency.

Status: skeleton. The design is in [docs/adr/0001-test-tone-and-noise-design.md](docs/adr/0001-test-tone-and-noise-design.md).
There is no editor yet, so the parameters are set from the host's generic view.

## Build

```sh
cargo test --lib                                # generator tests
cargo xtask bundle open_test_tone --release     # target/bundled/OpenTestTone.vst3 and .clap
cargo run --release --bin test-tone-standalone -- --input-device ""
```

## Licence

GPL-3.0-or-later (see COPYING).
