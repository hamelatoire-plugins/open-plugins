# Open Shimmer Reverb

A stereo shimmer reverb (VST3 and CLAP) in Rust, built with nice-plug and egui. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p shimmer --lib
cargo xtask bundle shimmer --release
cargo run --release --bin shimmer-standalone -- --input-device ""
```

## Rules the code depends on

- **Mix 0 is bit-transparent, and no latency is reported** (ADR 0001).
- **The lows never enter the shimmer send:** its high-pass stays at or above 150 Hz, and the shifter only pitches up (ADR 0001).
- **Loop gain stays below 1** at every setting, so the shimmer always decays (ADR 0001).
- **Every bass-voiced choice keeps the low end solid:** track down to 25 Hz, and listen on a real bass, since the tests check levels, decay and stability, not the sound.
- **Saved identities are permanent:** parameter `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID`.
