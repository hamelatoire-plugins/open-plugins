# Open Drum Synth

A drum synth instrument (VST3 and CLAP) in Rust, built with nice-plug: synthesised kick, snare, clap, hats and tom, each on its own MIDI note. Read the ADR in `docs/adr/` before changing what it covers; a `proposed` one isn't built.

## Commands

```sh
cargo test -p drum_synth --lib           # voices and plugin tests
cargo xtask bundle drum_synth --release  # target/bundled/DrumSynth.vst3 and .clap
cargo run -p drum_synth --release --bin drum-synth-standalone -- --midi-input ""
DRUM_EXAMPLES=<folder> cargo test -p drum_synth --lib listening_examples   # WAV files to listen to
```

## Where things are

- `src/voice.rs`: the drums and their notes (`Drum`), and what they are built from: a hit, a decay, noise, and `Voice`, which plays, restarts and chokes one drum. Its tests, in `src/voice/tests.rs`, measure each drum's sound.
- `src/swept.rs` (kick and tom), `src/snare.rs`, `src/hand_clap.rs`, `src/hat.rs`: how each drum sounds (ADR 0004).
- `src/lib.rs`: the parameters, the notes coming in, the mix and the plugin type. `Shared` there carries the clicks on the pads and the levels between the window and the audio thread. `src/editor.rs`: the window, a pad and four knobs for each drum, using the shared look (root ADR 0018). A pad's picture is drawn by a `Voice`, so it can't drift from the sound. `src/tests.rs` runs the whole plugin on a simulated host.

## Rules the code depends on

- **A change to a sound needs a listening check:** the tests only hold its pitch, length and level.
- **No NaNs or denormals out:** voices stop at a silence threshold rather than decaying forever.
- **Latency:** none. A voice that adds latency has to be reported to the host, and no footswitch may change it (nice-plug tells a CLAP host about a change outside `activate`, which CLAP 1.2 forbids).
- **Saved identities are permanent:** parameter `#[id]`s, the CLAP id, the VST3 class id and, once they exist, the AU codes and the installer ids. New controls go at the end.
