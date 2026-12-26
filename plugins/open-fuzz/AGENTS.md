# Open Fuzz

A bass fuzz (VST3 and CLAP; an Audio Unit is planned) in Rust, built with nice-plug. It is the fuzz from Open Bass Pedalboard with a bias that sags with the note (its ADR 0036), anti-aliased clipping (ADR 0025 and ADR 0053 there) and a clean low end under the fuzz. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p open_fuzz --lib           # the fuzz's processing: bypass, finite output, bias
cargo xtask bundle open_fuzz --release  # target/bundled/OpenFuzz.vst3 and .clap
cargo run --release --bin fuzz-standalone -- --input-device ""
```

## Where things are

- `src/fuzz.rs`: the fuzz itself: the clipper and its antiderivative, the bias, the Tone and Blend, and `Fuzz::process`.
- `src/lib.rs`: the parameters, the plugin shell and the settings the fuzz takes.
- `src/dsp.rs`, `src/oversampling.rs` and `src/analogue.rs`: trimmed copies from Open Bass Pedalboard (`crates/pedal-blocks` at the root, and its `src/oversampling.rs` and `src/analogue.rs`). A fix goes there too, and the copies are trimmed to what the fuzz uses.

## Rules the code depends on

- **Off is a bit-exact bypass, delayed by the latency** (`off_is_a_bit_exact_bypass_delayed_by_the_latency`). Pedals start off.
- **Latency is fixed:** the 2x oversampler's `OVERSAMPLE_LATENCY` (3 samples) is the only latency, reported from `activate` (`activate_reports_the_latency_with_the_fuzz_off`, ADR 0001). The dry path always has the same delay, on, off or fading, so no setting changes the latency and the Blend and the fade stay comb-free.
- **No NaNs or denormals out:** non-finite input is treated as silence, and the outputs are flushed.
- **Saved identities are permanent:** the parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID`, and, once they exist, the AU's codes and the installer's `AppId`.
- **Every effect is voiced for bass guitar:** keep the low end solid (the Blend, the DC block at 8 Hz) and track down to 25 Hz.
