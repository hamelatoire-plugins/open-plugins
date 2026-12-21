# Open Freeze

A bass freeze plugin in Rust (nice-plug). See README.md. Ported from the Open Bass Pedalboard freeze (ADR 0045 in that repository).

## Commands

```sh
cargo test --lib
cargo xtask bundle freeze --release
cargo run --release --bin freeze-standalone -- --input-device ""
```

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process`.
- **Zero latency:** the freeze holds sound it has already heard.
- **Off is a bit-exact bypass** (`off_is_a_bit_exact_bypass`).
- **Period lock:** the loop is a whole number of periods; keep the seam weights summing to one.
- **Saved identities are permanent:** parameter ids, the CLAP id and the VST3 class id.
- **GPL-3.0-or-later.**
