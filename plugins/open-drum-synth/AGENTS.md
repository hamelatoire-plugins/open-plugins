# Open Drum Synth

A drum synth instrument (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug: synthesised kick, snare, clap, hats and tom, each on its own MIDI note. `README.md` covers the features, how to build it and the release process. `docs/design.md` is the design note, and `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                      # voices and plugin tests
cargo xtask bundle drum_synth --release               # target/bundled/DrumSynth.vst3 and .clap
cargo run --release --bin drum-synth-standalone -- --input-device ""
```

## Where things are

- `src/kick.rs`: the kick voice. Each further drum gets its own module beside it.
- `src/lib.rs`: the parameters, the note map (`KICK_NOTE`) and the plugin's `process`.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`.
- **No NaNs or denormals out:** voices stop at a silence threshold rather than decaying forever.
- **Latency:** none. A voice that adds latency has to be reported to the host, and no footswitch may change it (nice-plug tells a CLAP host about a change outside `activate`, which CLAP 1.2 forbids).
- **Saved identities are permanent:** parameter `#[id]`s, the CLAP id, the VST3 class id and, once they exist, the AU codes and the installer ids. Renaming one breaks every saved session. New controls go at the end.
- **GPL-3.0-or-later:** a new dependency needs a GPL-compatible licence.
