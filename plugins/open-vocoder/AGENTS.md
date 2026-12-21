# Open Vocoder

A bass vocoder plugin (VST3 and CLAP, plus an Audio Unit on macOS) in Rust, built with nice-plug and egui. This repository is at the skeleton stage: the engine is a placeholder that applies output gain only. `README.md` covers the features, how to build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`; ADR 0001 (the design) is still proposed.

## Commands

```sh
cargo test --lib                                # parameter and skeleton tests
cargo xtask bundle vocoder --release            # target/bundled/OpenVocoder.vst3 and .clap
cargo run --release --bin vocoder-standalone -- --input-device ""
```

Check changes to the editor in a host or the standalone. Listen to changes on a real bass too: the tests check levels, latency and stability, not how it sounds.

## Where things are

- `src/lib.rs`: parameters and the plugin. The processing is a placeholder until ADR 0001 is built; the mix and output gain are wired already.
- `src/main.rs`: the standalone entry point.
- `docs/adr/0001-bass-vocoder-design.md`: the design, proposed.

## Rules the code depends on

- **Real-time safe `process`:** allocate nothing in `process` and never lock on the audio thread. Build the banks in `initialize()`.
- **Mix 0 is bit-transparent and there's no latency** (ADR 0001).
- **Every effect is voiced for bass:** keep the low end solid (the clean-lows crossover) and track down to 25 Hz.
- **Saved identities are permanent:** parameter `#[id]`s, `CLAP_ID`, `VST3_CLASS_ID` and the AU codes, once released. Rename nothing after a release; add new ones beside the old.
- **GPL-3.0-or-later:** the project's licence. A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests. Auto-merge is on once checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label. Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. Stage files by exact path.
