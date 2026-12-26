# Open Auto Gain

A standalone auto gain plugin (VST3 and CLAP) in Rust, built with nice-plug. It is the bass pedalboard's auto gain (its ADR 0022, with the measure and speed from its ADR 0050), ported as a plugin. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p auto_gain --lib           # the law and the processing tests
cargo xtask bundle auto_gain --release  # target/bundled/AutoGain.vst3 and .clap
cargo run --release --bin auto-gain-standalone -- --input-device ""
```

## Where things are

- `src/auto_gain.rs`: the level law, copied unchanged from Open Bass Pedalboard (`src/auto_gain.rs`, its ADR 0022 and ADR 0050). A fix goes there too.
- `src/dsp.rs`: the helpers the law needs, copied unchanged from what is now `crates/pedal-blocks`, at the root.
- `src/lib.rs`: the parameters, the sidechain reference and the plugin's `process`.

## Rules the code depends on

- **No NaNs or denormals out:** non-finite input is treated as silence, and the law flushes its states.
- **Off is a bit-exact unity gain:** `off_is_a_bit_exact_unity_gain` keeps that true.
- **No latency:** the law is causal, and the plugin reports none.
- **Saved identities are permanent:** the `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID` and the AU codes once released.
