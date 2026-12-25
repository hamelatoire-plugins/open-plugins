# Open Arpeggiator

A MIDI arpeggiator (VST3 and CLAP) in Rust, built with nice-plug. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p arpeggiator --lib           # ordering and held-key tests
cargo xtask bundle arpeggiator --release  # target/bundled/Arpeggiator.vst3 and .clap
```

## Where things are

- `src/order.rs`: the directions and the order the held keys are played in, as pure functions (ADR 0001).
- `src/lib.rs`: parameters, the held keys in press order, and the plugin type (ADR 0001).

## Rules the code depends on

- **Timing comes from the song position** (ADR 0001): don't add a free-running clock.
- **Saved identities are permanent:** parameter `#[id]`s, enum variant `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID` are saved by hosts.
