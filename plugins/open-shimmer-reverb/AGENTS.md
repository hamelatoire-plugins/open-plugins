# Open Shimmer Reverb

A stereo shimmer reverb (VST3 and CLAP) in Rust, built with nice-plug and egui. `README.md` covers the build. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib
cargo xtask bundle shimmer --release
cargo run --release --bin shimmer-standalone -- --input-device ""
```

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`.
- **Mix 0 is bit-transparent, and no latency is reported** (ADR 0001).
- **The lows never enter the shimmer send:** its high-pass stays at or above 150 Hz, and the shifter only pitches up (ADR 0001).
- **Loop gain stays below 1** at every setting, so the shimmer always decays (ADR 0001).
- **Every bass-voiced choice keeps the low end solid:** track down to 25 Hz, and listen on a real bass, since the tests check levels, decay and stability, not the sound.
- **Saved identities are permanent:** parameter `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID`. Renaming one breaks every saved session.
- **GPL-3.0-or-later:** a new dependency needs a GPL-compatible licence.
