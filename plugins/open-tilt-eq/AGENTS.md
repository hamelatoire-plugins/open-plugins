# Open Tilt EQ

A tilt EQ and a passive-style boost-and-cut EQ for bass, in Rust with nice-plug. See `README.md`.

## Commands

```sh
cargo test -p tilt_eq --lib
cargo xtask bundle tilt_eq --release
```

## Rules the code depends on

- **Bit-exact bypass:** every section at 0 dB is exactly unity (`biquad::tests`). Switching a
  section off must leave the signal bit for bit unchanged.
- **No latency.** Nothing in this plugin delays the signal.
- **No NaNs out:** non-finite samples are output as silence.
- **Saved identities are permanent:** parameter `#[id]`s, the CLAP id and the VST3 class id
  are saved by hosts.
- **Voiced for bass:** keep the low end solid and track down to 20 Hz.
