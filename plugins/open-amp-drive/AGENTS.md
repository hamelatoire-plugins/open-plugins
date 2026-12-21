# Open Amp Drive

An amp-style drive with a tone stack (VST3 and CLAP) in Rust with nice-plug. The DSP in
`src/drive.rs` is ported from the Open Bass Pedalboard's amp drive (ADR 0016, ADR 0035), and
`src/dsp.rs` is copied from it unchanged.

## Commands

```sh
cargo test --lib
cargo xtask bundle open_amp_drive --release
```

## Rules the code depends on

- `process` allocates nothing and never locks.
- Off, the drive is a bit-exact bypass.
- No NaNs or denormals out: non-finite output is replaced with silence.
- Saved identities are permanent: parameter `#[id]`s and the CLAP and VST3 IDs in `src/lib.rs`.
- Every control is voiced for bass guitar: keep the low end solid.

## Still to port from the pedalboard

- The 2x oversampling and the 3-sample dry alignment (`src/oversampling.rs`, ADR 0053).
- The editor, and the bypass fade (`Fade` in `src/dsp.rs`).
