# Open Amp Drive

An amp-style drive with a tone stack (VST3 and CLAP) in Rust with nice-plug. The DSP in
`src/drive.rs` is ported from the Open Bass Pedalboard's amp drive (its ADR 0016 and ADR 0035), and
its filters are `crates/pedal-blocks`, at the root and shared with it.

## Commands

```sh
cargo test -p open_amp_drive --lib
cargo xtask bundle open_amp_drive --release
```

## Rules the code depends on

- Off, the drive is a bit-exact bypass.
- No NaNs or denormals out: non-finite output is replaced with silence.
- Saved identities are permanent: parameter `#[id]`s and the CLAP and VST3 IDs in `src/lib.rs`.
- Every control is voiced for bass guitar: keep the low end solid.

## Still to port from the pedalboard

- The 2x oversampling and the 3-sample dry alignment (the pedalboard's `src/oversampling.rs`, its ADR 0053).
- The editor, and the bypass fade (`Fade` in `crates/pedal-blocks`).
