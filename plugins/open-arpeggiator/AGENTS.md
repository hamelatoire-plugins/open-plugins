# Open Arpeggiator

A MIDI arpeggiator (VST3 and CLAP) in Rust, built with nice-plug. `README.md` covers the features and how to build it. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                # ordering and held-key tests
cargo xtask bundle arpeggiator --release        # target/bundled/Arpeggiator.vst3 and .clap
```

## Where things are

- `src/order.rs`: the directions and the order the held keys are played in, as pure functions (ADR 0001).
- `src/lib.rs`: parameters, the held keys in press order, and the plugin type (ADR 0001).

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` is on.
- **Timing comes from the song position** (ADR 0001): don't add a free-running clock.
- **Saved identities are permanent:** parameter `#[id]`s, enum variant `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID` are saved by hosts. Add new ones beside the old ones; never rename.
- **GPL-3.0-or-later:** a new dependency needs a GPL-compatible licence.
