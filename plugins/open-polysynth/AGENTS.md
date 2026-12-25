# Open Polysynth

An eight-voice subtractive polysynth (VST3 and CLAP) in Rust, built with nice-plug: three oscillators (sine, saw, square), a resonant low-pass filter and an ADSR. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p polysynth --lib           # voice, engine and parameter tests
cargo xtask bundle polysynth --release  # target/bundled/OpenPolysynth.vst3 and .clap
cargo run --release --bin polysynth-standalone
```

The tests cover the sound engine only. Listen to changes to the oscillators, the filter or the envelope in a host or the standalone: the tests check pitch, levels and stability, not how it sounds.

## Where things are

- `src/voice.rs`: one voice: the oscillators (PolyBLEP), the ADSR and the state-variable filter. `Voice::next_sample` is the hot path.
- `src/lib.rs`: the engine (voice allocation and stealing), the parameters, the MIDI handling and the plugin's identity. The editor is not built yet (`type Editor = ()`).
- `docs/adr/0001-design.md`: the first version's design, scope and what is left out.

## Rules the code depends on

- **No latency.** The synth reports none. A change that adds latency needs an ADR first, since a host compensates for it.
- **Saved identities are permanent:** parameter `#[id]`s, `CLAP_ID` and `VST3_CLASS_ID` (`HamelatoirePolyS`). Add new ones at the end.
- **Stealing fades, never clicks:** a releasing voice is taken first, and a release always takes at least 5 ms (`MIN_RELEASE`).
