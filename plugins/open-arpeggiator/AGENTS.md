# Open Arpeggiator

A MIDI arpeggiator (VST3 and CLAP) in Rust, built with nice-plug. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p arpeggiator --lib           # timing, order and held-key tests
cargo xtask bundle arpeggiator --release  # target/bundled/Arpeggiator.vst3 and .clap
```

## Where things are

- `src/arp.rs`: the rates, and the timing: which sample each note starts and ends on.
- `src/order.rs`: the held keys, the directions and the order the keys are played in.
- `src/lib.rs`: parameters, MIDI in, bypass, MIDI out and the plugin type.
- `src/tests.rs`: the whole plugin on a simulated host.

## Rules the code depends on

- **Timing comes from the song position:** don't add a free-running clock. `notes_land_on_the_exact_sample_at_any_tempo_rate_and_block_size` holds it.
- **No hanging notes:** `Arp` sends every note-on and remembers the note until its note-off. Any new way for playback to stop or move calls `Arp::stop` or `Arp::release`. `nothing_hangs_after_a_stop_a_bypass_a_reset_or_new_settings` holds it: add new settings to its list.
- **Saved identities are permanent:** parameter `#[id]`s, enum variant `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID` are saved by hosts.
