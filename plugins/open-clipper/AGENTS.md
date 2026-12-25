# Open Clipper

A soft and hard clipper plugin (VST3 and CLAP) in Rust, built with nice-plug. `README.md` covers the features and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                          # curves, oversampling latency and the dry alignment, non-finite input
cargo xtask bundle clipper --release      # target/bundled/<name>.vst3 and .clap
cargo run --release --bin clipper-standalone -- --input-device ""
```

## Where things are

- `src/clipper.rs`: the whole signal path, with no nice-plug dependency, so the tests drive it directly: drive, the soft (`tanh`) or hard (clamp) curve at 2x, the ceiling and the dry mix.
- `src/clipper.rs` `Oversampler`: the 2x polyphase IIR half-band, copied from Open Bass Pedalboard's `src/oversampling.rs` (its ADR 0053). A fix goes there too. The one difference in the filter is that this copy flushes its allpass states.
- `src/lib.rs`: parameters, latency reporting and the plugin.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` (enabled in `Cargo.toml`) fails debug builds that allocate in `process`.
- **Latency is fixed:** the oversampler's round trip, `OVERSAMPLE_LATENCY` (3 samples), is reported from `activate` and never changes, since CLAP forbids a latency change outside `activate`. The dry path is delayed by the same amount. There is no footswitch or oversampling choice that would change it.
- **No NaNs out:** non-finite input is treated as silence (`non_finite_input_is_silence`).
- **No subnormals out:** the oversampler's allpass states are flushed below 1e-20 (`a_silent_tail_decays_to_zero_not_to_subnormals`).
- **Saved identities are permanent:** the parameter `#[id]`s, the `ShapeType` variant `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID`. Renaming one breaks every saved session.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.
