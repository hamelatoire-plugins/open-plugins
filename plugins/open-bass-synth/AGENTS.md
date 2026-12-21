# Open Bass Synth

A monophonic bass synth plugin (VST3 and CLAP) in Rust, built with nice-plug. It is a port of the
synth pedal in [Open Bass Pedalboard](https://github.com/hamelatoire-plugins/open-bass-pedalboard):
ADR 0018 (the synth and its eleven voices) and ADR 0034 (the pitch tracker and the sound research).
The pedalboard's ADRs are the reference for why things are the way they are; read ADR 0034 before
changing the tracker.

## Commands

```sh
cargo test --lib                              # tracker, voices and bypass tests
cargo run --release --bin bass-synth-standalone -- --input-device ""
```

## Where things are

- `src/synth.rs`: the engine (the tracker, the voices and the filter). Its building blocks are copies
  of the pedalboard's `dsp.rs` and `effects.rs`, so a fix goes there too.
- `src/lib.rs`: parameters and the plugin. `SynthVoice` (its variant ids are saved in sessions) must
  match `synth::VOICES` in order.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process`. The tracker's buffers are allocated in
  `Synth::new`.
- **Bit-exact bypass when off:** `synth_is_silent_and_exact_when_off`.
- **No latency:** the pitch check only reads past samples, so `activate` reports zero.
- **Saved identities are permanent:** parameter `#[id]`s, enum variant `#[id]`s and the CLAP and VST3
  ids. Add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence.
