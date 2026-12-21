# Open Dynamic EQ

A dynamic EQ plugin (VST3 and CLAP) in Rust, built with nice-plug. A band whose gain follows its own level: it cuts when loud or boosts when quiet. `README.md` covers the features and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                # DSP tests on synthetic signals
cargo xtask bundle dynamic_eq --release         # target/bundled/OpenDynamicEq.vst3 and .clap
cargo run --release --bin dynamic-eq-standalone -- --input-device ""
```

The tests cover the DSP only. Listen to changes on a real bass: the tests check level, pitch and stability, not how it sounds.

## Where things are

- `src/dyneq.rs`: the DSP, with no plugin types: the TPT state-variable filter, the band detector, the gain computer and the smoothing. Most behaviour is tested here.
- `src/lib.rs`: parameters and the plugin wrapper.
- `src/main.rs`: the standalone entry point.

## Rules the code depends on

- **Bit-exact at 0 dB:** the bell is `x + (G − 1) · bp(x)`, so at G = 1 the output is the input sample for sample (ADR 0001). Keep that form; `a_band_that_never_acts_is_bit_exact` checks it.
- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate there.
- **Bass:** the band goes down to 25 Hz. Keep the lowest band frequency at 25 Hz.
- **No latency:** the plugin reports none, so keep it that way unless ADR 0001's look-ahead question is decided.
- **No NaNs out:** non-finite input is treated as silence (`stays_finite_at_the_extremes`).
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID`. Renaming one breaks every saved session.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Not built yet

This is the skeleton: no editor, no installer, no AU, no CI workflow, no site. They come with the first real version (see ADR 0001).
