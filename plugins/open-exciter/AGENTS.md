# Open Exciter

A harmonic exciter plugin (VST3 and CLAP) in Rust with nice-plug. The signal path is in
`src/dsp/exciter.rs` and the plugin wrapper in `src/lib.rs`. Read `docs/adr/` before changing
what an ADR covers; an ADR marked `proposed` isn't built yet.

- Generate harmonics only above the crossover. The lows must pass untouched.
- `process` allocates nothing and never locks.
- Amount at zero must stay a bit-exact bypass (`zero_amount_is_a_bit_exact_bypass`).
- Report no latency unless an ADR says otherwise.
