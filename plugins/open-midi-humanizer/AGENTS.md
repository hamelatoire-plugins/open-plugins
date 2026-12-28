# Open MIDI Humanizer

A MIDI humanizer (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug: each note's velocity moves by a seeded amount, so a sequenced part varies but replays the same way. It is an early skeleton with no editor; timing and length jitter are planned (ADR 0003). Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p midi_humanizer --lib
cargo xtask bundle midi_humanizer --release
```

The tests cover the offsets, not the MIDI. Check changes to `process` in a real host too.

## Where things are

- `src/humanize.rs`: `offset`, the hash every random value comes from, and its purpose tags (ADR 0002).
- `src/lib.rs`: the parameters, `process` and the plugin's identities.
- `packaging.toml`: what the shared scripts in the root `packaging/` build the Audio Unit from (root ADR 0015).

## Rules the code depends on

- **Offsets are deterministic** (ADR 0002): every one comes from `offset(seed, note, count, purpose)`, never from a generator that advances on its own or from the clock. A new kind of jitter gets its own `PURPOSE_` tag, so it doesn't move with the velocity.
- **Timing jitter will be late only** (ADR 0003): a note pulled early needs look-ahead, which is latency. A note-off is delayed as much as its note-on.
- **No placeholder controls** (ADR 0003): a control appears when what it does is built.
- **Saved identities are permanent:** the parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID` and in `packaging.toml` the AU's codes and identifier.
