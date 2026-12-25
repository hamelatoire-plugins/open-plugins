# Open Drum Synth

A drum synth instrument (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug: synthesised kick, snare, clap, hats and tom, each on its own MIDI note. `docs/design.md` is the design note, and Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p drum_synth --lib           # voices and plugin tests
cargo xtask bundle drum_synth --release  # target/bundled/DrumSynth.vst3 and .clap
cargo run --release --bin drum-synth-standalone -- --input-device ""
```

## Where things are

- `src/kick.rs`: the kick voice. Each further drum gets its own module beside it.
- `src/lib.rs`: the parameters, the note map (`KICK_NOTE`) and the plugin's `process`.

## Rules the code depends on

- **No NaNs or denormals out:** voices stop at a silence threshold rather than decaying forever.
- **Latency:** none. A voice that adds latency has to be reported to the host, and no footswitch may change it (nice-plug tells a CLAP host about a change outside `activate`, which CLAP 1.2 forbids).
- **Saved identities are permanent:** parameter `#[id]`s, the CLAP id, the VST3 class id and, once they exist, the AU codes and the installer ids. New controls go at the end.
