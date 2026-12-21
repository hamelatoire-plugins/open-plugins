# Open Octaver

A bass octaver plugin (VST3 and CLAP) in Rust, built with nice-plug. The engine is ported from Open Bass Pedalboard (ADR 0030, copied in `docs/adr/`). Read the ADR before changing how the tracking, the lock-out or the gate works.

## Commands

```sh
cargo test --lib
cargo xtask bundle octaver --release
cargo run --release --bin octaver-standalone -- --input-device ""
```

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread.
- **Everything off is a bit-exact bypass:** `off_is_a_bit_exact_bypass`. The plugin starts on, so the bypass is the On switch.
- **No latency:** `activate` reports 0 samples. Nothing in the octaver delays the signal.
- **No NaNs out:** non-finite input is handled and outputs are finite (`nothing_non_finite_comes_out`).
- **Bass low end:** every octave is voiced for bass; track down to about 25 Hz (the 260 Hz low-pass in front of the tracker is on purpose).
- **Saved identities are permanent:** the parameter `#[id]`s (`on`, `sub`, `dry`, `up`, `sub2`) and the CLAP and VST3 IDs in `src/lib.rs` must not change once released.
- `src/dsp.rs` is copied unchanged from Open Bass Pedalboard; a fix goes there too.
- GPL-3.0-or-later. A new dependency needs a GPL-compatible licence.
