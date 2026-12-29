# Tap Tempo Clock

Taps in, MIDI clock out (VST3, CLAP and a standalone), in Rust, built with nice-plug. Read the ADR in `docs/adr/` before changing what it covers.

## Commands

```sh
cargo test -p tap_tempo_clock --lib   # taps, clock timing, and the whole plugin on a simulated host
cargo run -p tap_tempo_clock --bin tap-tempo-clock-standalone -- --midi-output ""   # lists the MIDI ports
```

## Where things are

- `src/tap.rs`: taps to a tempo.
- `src/clock.rs`: which clock messages are due, on which sample, and their bytes.
- `src/lib.rs`: parameters, where the tempo comes from, and how each format carries a message (`clock_event`).
- `src/tests.rs`: the whole plugin on a simulated host.

## Rules the code depends on

- **VST3 sends no clock** because it has no message for a tick (ADR 0001). Don't send a tick as something else.
- **The CLAP event relies on how nice-plug builds a controller.** `clap_events_hold_the_clocks_own_bytes` holds it: run it after changing the nice-plug pin.
- **Every way to stop sends one Stop,** and only after a Start or Continue: go through `Clock::stop`.
- **Saved identities are permanent:** the parameter and enum `#[id]`s, the persist key `tapped` and its format, `CLAP_ID` and `VST3_CLASS_ID`.
