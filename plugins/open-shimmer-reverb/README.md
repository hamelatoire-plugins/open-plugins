# Open Shimmer Reverb

A stereo shimmer reverb (VST3 and CLAP) in Rust, built with nice-plug. Each repeat of the tail is pitched up, so the tail rises into air. The lows are kept out of the loop so a bass never builds up.

**Status:** skeleton. The plugin builds and loads, but the engine passes the input through; the reverb and the shimmer come next. See [`docs/adr/0001-shimmer-reverb-design.md`](docs/adr/0001-shimmer-reverb-design.md) for the design and the plan.

## Build

```sh
cargo test --lib                                # the tests
cargo xtask bundle shimmer --release            # target/bundled/OpenShimmerReverb.vst3 and .clap
cargo run --release --bin shimmer-standalone -- --input-device ""
```

## Licence

GPL-3.0-or-later. See [COPYING](COPYING).
