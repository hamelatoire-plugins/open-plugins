# Open Correlation Meter

A stereo correlation and true-peak meter plugin (VST3 and CLAP) in Rust, built with nice-plug and egui. It reads how alike the left and right channels are (+1 mono, 0 unrelated, -1 phase-cancelled) and the true peak to BS.1770-4.

**Status: skeleton.** Correlation is implemented and tested. True peak and the editor come next; see [ADR 0001](docs/adr/0001-correlation-and-true-peak-design.md) for the plan.

## Build

```sh
cargo test --lib                              # correlation tests
cargo xtask bundle correlation --release      # target/bundled/*.vst3 and .clap
cargo run --release --bin correlation-standalone -- --input-device ""
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
