# Open Vocoder

A bass vocoder plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug. It's unreleased. Read ADR 0001 (the design) in `docs/adr/` before changing what it covers.

## Commands

```sh
cargo test -p vocoder --lib           # parameter and engine tests
cargo xtask bundle -p vocoder --release  # target/bundled/OpenVocoder.vst3 and .clap
cargo run --release --bin vocoder-standalone -- --input-device ""
```

Listen to changes on a real bass and a voice: the tests check levels, latency and stability, not how it sounds.

## Where things are

- `src/lib.rs`: the parameters and the plugin.
- `src/vocoder.rs`: the engine: the envelopes, the clean lows and the mix. Its tests are in `src/vocoder/tests.rs`.
- `src/vocoder/bank.rs`: the 16 band-pass filters, for the input and the carrier alike.
- `src/vocoder/carrier.rs`: the saw and the noise, and the gains that make their bands level.
- `src/view.rs`: what the audio thread tells the window, through atomics only.
- `src/editor.rs`: the window. `docs/screenshots/plugin.png` is the picture `vocoder` that `every_control_is_reached_from_the_keyboard_at_the_smallest_size` saves in the folder `LOOK_PICTURES` names.
- `src/main.rs`: the standalone entry point.
- `docs/adr/0001-bass-vocoder-design.md`: the design.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. Build the banks in `activate` (`processing_never_allocates`).
- **Mix 0 is bit-transparent and there's no latency** (ADR 0001; `mix_zero_is_bit_transparent`, `a_click_comes_out_at_once`).
- **Every effect is voiced for bass:** the input's own lows stay in below the crossover, down to 25 Hz and at every mix (`the_lows_are_the_inputs_own`, `the_lows_stay_full_at_every_mix`).
- **Saved identities are permanent:** parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID` and the AU codes, once released. Rename nothing after a release; add new ones beside the old.
